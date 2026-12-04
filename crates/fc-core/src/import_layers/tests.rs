//! Tests of the web, SVG and paste imports: the conversion on its own, the round trip of our own HTML export (DA-W4),
//! and the `import_layers` operation of `design_apply`.

use super::*;
use crate::author::{Author, Stamp};
use crate::command::{self, Command, Outcome};
use crate::design_tree::apply::ImportLayersOp;
use crate::design_tree::spec::{Align, ColorValue, Dimension, Justify, LayoutMode, NumberValue, PaddingValue, TrackValue, TracksValue};
use crate::design_tree::{DesignApply, DesignCommand, DesignOp, DesignRead, NodeRef, NodeType, ReadField, read};
use crate::model::ItemKind;
use crate::workspace::{BoardId, Workspace};
use serde_json::json;

fn stamp() -> Stamp {
    Stamp { by: Author::User, at_ms: 0 }
}

fn design_board() -> (Workspace, BoardId) {
    let mut workspace = Workspace::default();
    let board = workspace.add_project("Design");
    (workspace, board)
}

fn page(html: &str, base_url: Option<&str>) -> Converted {
    let page = WebPage { html: html.to_owned(), stylesheets: Vec::new(), base_url: base_url.map(str::to_owned) };
    convert_html(&page, &WebOptions::default(), &BTreeMap::new()).expect("a page converts")
}

fn all<'a>(spec: &'a NodeSpec, out: &mut Vec<&'a NodeSpec>) {
    out.push(spec);
    for child in &spec.children {
        all(child, out);
    }
}

fn of_type(root: &NodeSpec, node_type: NodeType) -> Vec<&NodeSpec> {
    let mut found = Vec::new();
    all(root, &mut found);
    found.retain(|spec| spec.node_type == node_type);
    found
}

fn named<'a>(root: &'a NodeSpec, name: &str) -> &'a NodeSpec {
    let mut found = Vec::new();
    all(root, &mut found);
    found.into_iter().find(|spec| spec.props.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("no layer named {name}"))
}

/// A text layer's words, plain or as rich text.
fn words(spec: &NodeSpec) -> String {
    spec.props.text.clone().or_else(|| spec.props.rich_text.clone()).unwrap_or_default()
}

fn import(workspace: &mut Workspace, board: BoardId, op: ImportLayersOp) -> Result<Outcome, String> {
    let apply = DesignApply { board, ops: vec![DesignOp::ImportLayers(op)] };
    command::apply(workspace, &Command::Design(DesignCommand::Apply(apply)), &stamp()).map_err(|error| error.0)
}

fn svg_op(svg: &str) -> ImportLayersOp {
    ImportLayersOp {
        source: LayerSource::Svg { svg: svg.to_owned() },
        parent: None,
        x: None,
        y: None,
        width: None,
        height: None,
        assets: BTreeMap::new(),
        replace: None,
        key: Some("logo".to_owned()),
    }
}

const PAGE: &str = r##"<!doctype html><html><head><title>Acme</title><style>
  body { margin: 0; font-family: "Inter", sans-serif; }
  .bar { display: flex; justify-content: space-between; align-items: center; gap: 12px; padding: 8px 16px; background: #112233; }
  .bar a { color: #ffffff; font-size: 14px; }
  .hero { padding: 32px; }
  .hero h1 { font-size: 40px; font-weight: 700; margin: 0 0 12px; }
  .hero p { margin: 0; color: #555555; }
  .cards { display: grid; grid-template-columns: repeat(2, 1fr); gap: 16px; }
  .card { border: 1px solid #cccccc; border-radius: 8px; padding: 12px; box-shadow: 0 2px 4px rgba(0,0,0,0.2); }
  .badge { position: absolute; left: 10px; top: 20px; }
  .hidden { display: none; }
</style></head><body>
<div class="bar"><span>Acme</span><nav><a href="/a">One</a> <a href="/b">Two</a></nav></div>
<section class="hero"><h1>Hello</h1><p>World <strong>bold</strong> text</p></section>
<div class="cards"><div class="card">A</div><div class="card"><img src="/x.png" alt="Logo" width="40" height="30"></div></div>
<div class="badge">new</div>
<div class="hidden">secret</div>
</body></html>"##;

#[test]
fn a_page_becomes_frames_with_auto_layout_text_paint_and_images() {
    let converted = page(PAGE, Some("https://example.com/site/page.html"));
    let root = &converted.tree.root;
    assert_eq!(root.node_type, NodeType::Frame);
    assert_eq!(root.props.name.as_deref(), Some("Acme"), "the title names the page");
    assert_eq!(root.props.width, Some(Dimension::Fixed(1280.0)));
    assert_eq!(root.props.layout, Some(LayoutMode::Vertical));

    let bar = named(root, "Bar");
    assert_eq!(bar.props.layout, Some(LayoutMode::Horizontal));
    assert_eq!(bar.props.justify, Some(Justify::SpaceBetween));
    assert_eq!(bar.props.align, Some(Align::Center));
    assert_eq!(bar.props.gap, Some(NumberValue::Number(12.0)));
    assert_eq!(bar.props.padding, Some(PaddingValue::Sides(vec![8.0, 16.0, 8.0, 16.0])));
    assert_eq!(bar.props.fill, Some(ColorValue::Rgba([0x11, 0x22, 0x33, 255])));
    assert_eq!(bar.children.len(), 2, "the brand text and the links' text");
    assert!(words(&bar.children[1]).contains("One") && words(&bar.children[1]).contains("Two"));

    let hero = named(root, "Hero");
    assert_eq!(hero.props.padding, Some(PaddingValue::Sides(vec![32.0; 4])));
    assert_eq!(hero.props.gap, Some(NumberValue::Number(12.0)), "the margin between the heading and the text is the gap");
    let heading = &hero.children[0];
    assert_eq!(heading.props.font_size, Some(NumberValue::Number(40.0)));
    assert_eq!(heading.props.font_weight, Some(700));
    assert_eq!(heading.props.font_family.as_deref(), Some("Inter"));
    assert!(words(&hero.children[1]).contains("**bold**"), "inline markup is rich text: {}", words(&hero.children[1]));

    let cards = named(root, "Cards");
    assert_eq!(cards.props.layout, Some(LayoutMode::Grid));
    assert_eq!(
        cards.props.columns,
        Some(TracksValue::Tracks(vec![TrackValue::Text("1fr".into()), TrackValue::Text("1fr".into())]))
    );
    let card = &cards.children[0];
    assert_eq!(card.props.stroke_width, Some(NumberValue::Number(1.0)));
    assert_eq!(card.props.radius, Some(NumberValue::Number(8.0)));
    assert_eq!(card.props.effects.as_ref().map(Vec::len), Some(1), "the box shadow is an effect");
    assert_eq!(card.props.padding, Some(PaddingValue::Sides(vec![13.0; 4])), "padding plus the border");

    let badge = of_type(root, NodeType::Text).into_iter().find(|text| words(text) == "new").expect("the badge");
    assert_eq!(badge.props.absolute, Some(true));
    assert_eq!((badge.props.x, badge.props.y), (Some(10.0), Some(20.0)));
    assert!(!of_type(root, NodeType::Text).iter().any(|text| words(text) == "secret"), "display: none is left out");

    assert_eq!(converted.images, vec!["https://example.com/x.png".to_owned()]);
    let stand_in = &cards.children[1].children[0];
    assert_eq!(stand_in.node_type, NodeType::Rect, "an image that wasn't downloaded is a grey rectangle");
    assert_eq!(stand_in.props.width, Some(Dimension::Fixed(40.0)));
    assert!(converted.warnings.iter().any(|warning| warning.contains("not loaded")), "{:?}", converted.warnings);
}

#[test]
fn downloaded_pictures_become_image_layers_and_image_fills() {
    let mut assets = BTreeMap::new();
    assets.insert(
        "https://example.com/x.png".to_owned(),
        ImportedImage { asset: "abc123.png".to_owned(), width: 80.0, height: 60.0 },
    );
    assets.insert(
        "https://example.com/bg.jpg".to_owned(),
        ImportedImage { asset: "def456.jpg".to_owned(), width: 800.0, height: 400.0 },
    );
    let page = WebPage {
        html: r#"<div style="background: url(/bg.jpg) cover; height: 200px"><img src="/x.png"></div>"#.to_owned(),
        stylesheets: Vec::new(),
        base_url: Some("https://example.com/".to_owned()),
    };
    let converted = convert_html(&page, &WebOptions::default(), &assets).unwrap();
    let images = of_type(&converted.tree.root, NodeType::Image);
    assert_eq!(images.len(), 1);
    assert_eq!(images[0].props.asset.as_deref(), Some("abc123.png"));
    assert_eq!(images[0].props.width, Some(Dimension::Fixed(80.0)), "the natural size when the page gives none");
    let frames = of_type(&converted.tree.root, NodeType::Frame);
    let with_fill = frames.iter().find(|frame| frame.props.fills.is_some()).expect("the background image");
    assert!(matches!(with_fill.props.fills.as_ref().unwrap()[0].kind, FillKind::Image { .. }));
    assert_eq!(converted.images.len(), 2);
}

use crate::paint::FillKind;

#[test]
fn a_centred_max_width_container_and_inline_svg_are_read() {
    let converted = page(
        r#"<style>.wrap { max-width: 600px; margin: 0 auto }</style>
           <div class="wrap"><p>hi</p><svg width="24" height="24" viewBox="0 0 24 24"><path d="M2 2h20v20H2z" fill="red"/></svg></div>"#,
        None,
    );
    let root = &converted.tree.root;
    assert_eq!(root.props.align, Some(Align::Center), "an auto-margin container centres in its parent");
    let wrap = named(root, "Wrap");
    assert_eq!(wrap.props.max_width, Some(600.0));
    let svg = named(root, "SVG");
    assert_eq!(svg.node_type, NodeType::Frame);
    assert_eq!(converted.tree.paths.len(), 1, "the inline svg's path");
    assert!(converted.tree.paths.keys().next().unwrap().starts_with("svg1_"));
}

#[test]
fn our_own_html_export_comes_back_as_the_same_structure() {
    let (mut workspace, board) = design_board();
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "root", "name": "Card", "width": 400,
        "layout": "vertical", "gap": 12, "padding": [16, 24], "fill": "#FFFFFF", "children": [
            { "type": "text", "name": "Title", "text": "Customers", "font_size": 24, "font_weight": 600 },
            { "type": "frame", "name": "Row", "layout": "horizontal", "gap": 8, "children": [
                { "type": "text", "text": "Alpha" }, { "type": "text", "text": "Beta" } ] },
            { "type": "rect", "name": "Bar", "width": "fill", "height": 4, "fill": "#0070D6" }
        ] } }]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    let outcome = command::apply(&mut workspace, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap();
    let palette = crate::variables::Palette::of(&workspace, board);
    let code = crate::export::code::export(
        &workspace.board(board).unwrap().doc,
        &palette,
        &workspace.project_info(board).fonts,
        outcome.names["root"],
    )
    .unwrap();

    let page = WebPage { html: code.html.clone(), stylesheets: vec![code.css.clone()], base_url: None };
    let converted = convert_html(&page, &WebOptions::default(), &BTreeMap::new()).unwrap();
    let card = &converted.tree.root.children[0];
    assert_eq!(card.node_type, NodeType::Frame);
    assert_eq!(card.props.layout, Some(LayoutMode::Vertical), "flex-direction: column came back as a vertical layout");
    assert_eq!(card.props.gap, Some(NumberValue::Number(12.0)));
    assert_eq!(card.props.padding, Some(PaddingValue::Sides(vec![16.0, 24.0, 16.0, 24.0])));
    assert_eq!(card.props.fill, Some(ColorValue::Rgba([255, 255, 255, 255])));
    assert_eq!(card.children.len(), 3);
    let row = &card.children[1];
    assert_eq!(row.props.layout, Some(LayoutMode::Horizontal));
    assert_eq!(row.props.gap, Some(NumberValue::Number(8.0)));
    let texts: Vec<String> = of_type(card, NodeType::Text).iter().map(|text| words(text)).collect();
    assert_eq!(texts, ["Customers", "Alpha", "Beta"]);
    let title = &card.children[0];
    assert_eq!((title.props.font_weight, title.props.font_size.clone()), (Some(600), Some(NumberValue::Number(24.0))));
    let bar = &card.children[2];
    assert_eq!(bar.props.fill, Some(ColorValue::Rgba([0x00, 0x70, 0xD6, 255])));
    assert_eq!(bar.props.height, Some(Dimension::Fixed(4.0)));

    // The imported tree goes through design_apply like any other and the layers read back the same.
    let (mut again, board) = design_board();
    let op = ImportLayersOp {
        source: LayerSource::Html { html: code.html, stylesheets: vec![code.css], base_url: None },
        parent: None,
        x: Some(0.0),
        y: Some(0.0),
        width: None,
        height: None,
        assets: BTreeMap::new(),
        replace: None,
        key: Some("page".to_owned()),
    };
    let outcome = import(&mut again, board, op).unwrap();
    let tree = read(
        &again.board(board).unwrap().doc,
        &DesignRead { board, ids: Some(vec![outcome.names["page"]]), fields: vec![ReadField::Layout], ..Default::default() },
    )
    .unwrap();
    let frames = tree.nodes.iter().filter(|node| node.node_type == NodeType::Frame).count();
    let texts = tree.nodes.iter().filter(|node| node.node_type == NodeType::Text).count();
    assert_eq!((frames, texts), (4, 3), "page, card, row and bar; three texts");
    // The page frame is named after the page's title, which is the card's name too: the card is the other one.
    let page_id = outcome.names["page"];
    let card = tree.nodes.iter().find(|node| node.name == "Card" && node.id != page_id).expect("the card keeps its name");
    assert_eq!(card.layout.as_ref().map(|layout| (layout.layout.as_str(), layout.gap)), Some(("vertical", 12.0)));
}

#[test]
fn an_svg_becomes_a_frame_with_shapes_and_a_bezier_path_item() {
    let (mut workspace, board) = design_board();
    let mut op = svg_op(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><g id="Mark">
            <rect x="1" y="1" width="6" height="6" fill="#ff0000"/>
            <path d="M12 4 C18 4 18 14 12 14 S6 4 12 4 Z" fill="none" stroke="#000" stroke-width="2"/></g></svg>"##,
    );
    op.x = Some(10.0);
    op.y = Some(20.0);
    op.width = Some(48.0);
    let outcome = import(&mut workspace, board, op).unwrap();
    assert_eq!(outcome.names.keys().collect::<Vec<_>>(), ["logo"], "the path rectangles' keys don't leak out");
    let doc = &workspace.board(board).unwrap().doc;
    let frame = doc.item(outcome.names["logo"]).unwrap();
    assert_eq!(frame.transform.size, crate::math::v2(48.0, 48.0), "the height keeps the proportions");
    assert_eq!(frame.transform.pos - frame.transform.size * 0.5, crate::math::v2(10.0, 20.0));
    let paths: Vec<_> = doc.items.iter().filter(|item| matches!(item.kind, ItemKind::Path { .. })).collect();
    assert_eq!(paths.len(), 1);
    let ItemKind::Path { points, closed } = &paths[0].kind else { unreachable!() };
    // Two anchors with handles: the closing point equals the first, so it is dropped.
    assert!(*closed && points.len() >= 2);
    assert!(points.iter().any(|point| point.handle.length() > 0.5), "the curve keeps its handles");
    assert!(paths[0].key.is_none());
    assert!(paths[0].frame.is_some(), "the path is inside the frame");
    assert_eq!(paths[0].style.stroke_width, 4.0, "the stroke scales with the frame (2 × 2)");
    assert!(doc.items.iter().any(|item| matches!(item.kind, ItemKind::Rect { .. })), "the rectangle");
    assert!(doc.items.iter().any(|item| matches!(item.kind, ItemKind::Group(_))), "the <g> is a group");
}

#[test]
fn two_imports_in_one_call_do_not_share_path_keys() {
    let (mut workspace, board) = design_board();
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><path d="M0 0 L10 0 L10 10 Z"/></svg>"##;
    let mut first = svg_op(svg);
    first.key = Some("a".into());
    let mut second = svg_op(svg);
    second.key = Some("b".into());
    let apply = DesignApply { board, ops: vec![DesignOp::ImportLayers(first), DesignOp::ImportLayers(second)] };
    command::apply(&mut workspace, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap();
    let doc = &workspace.board(board).unwrap().doc;
    assert_eq!(doc.items.iter().filter(|item| matches!(item.kind, ItemKind::Path { .. })).count(), 2);
}

#[test]
fn convert_to_layers_takes_the_place_and_size_of_the_card() {
    let (mut workspace, board) = design_board();
    let ops = json!([{ "op": "insert", "node": { "type": "rect", "key": "card", "x": 5, "y": 6, "width": 100, "height": 50 } }]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    let card = command::apply(&mut workspace, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap().names["card"];
    let mut op = svg_op(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 10"><circle cx="10" cy="5" r="4"/></svg>"##);
    op.replace = Some(NodeRef::Id(card));
    let outcome = import(&mut workspace, board, op).unwrap();
    let doc = &workspace.board(board).unwrap().doc;
    assert!(doc.item(card).is_none(), "the card is gone");
    let frame = doc.item(outcome.names["logo"]).unwrap();
    assert_eq!(frame.transform.size, crate::math::v2(100.0, 50.0));
    assert_eq!(frame.transform.pos - frame.transform.size * 0.5, crate::math::v2(5.0, 6.0));
}

#[test]
fn a_tree_from_outside_is_checked_before_it_is_inserted() {
    let (mut workspace, board) = design_board();
    let root: NodeSpec = serde_json::from_value(json!({ "type": "frame", "width": 50, "height": 50, "children": [
        { "type": "rect", "key": "k", "width": 10, "height": 10 } ] }))
    .unwrap();
    let shape = PathShape { points: vec![PathPoint { p: crate::math::v2(0.0, 0.0), handle: crate::math::V2::ZERO }], closed: false };
    let mut paths = BTreeMap::new();
    paths.insert("k".to_owned(), shape);
    let mut op = svg_op("");
    op.source = LayerSource::Tree(LayerTree { root, paths });
    let error = import(&mut workspace, board, op).unwrap_err();
    assert!(error.contains("points"), "{error}");
    assert!(workspace.board(board).unwrap().doc.items.is_empty(), "nothing was inserted");
}

#[test]
fn pasted_text_is_sorted_into_svg_html_figma_or_nothing() {
    assert_eq!(sniff_paste(r#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"></svg>"#), Some(Pasted::Svg));
    assert_eq!(sniff_paste("<div style=\"display:flex\"><p>Hi</p></div>"), Some(Pasted::Html));
    assert_eq!(sniff_paste("<meta charset=utf-8><span data-metadata=\"<!--(figmeta)eyJ9(/figmeta)-->\"></span>"), Some(Pasted::FigmaBinary));
    assert_eq!(sniff_paste("just a sentence"), None);
    assert_eq!(sniff_paste("<unknown-thing>"), None);
    assert_eq!(sniff_paste("x < 3 && y > 2"), None);
    assert_eq!(sniff_paste("   "), None);
}

#[test]
fn addresses_resolve_against_the_page_and_unsafe_ones_do_not() {
    let base = Some("https://example.com/a/b/page.html?x=1#top");
    assert_eq!(resolve_url(base, "img/c.png").as_deref(), Some("https://example.com/a/b/img/c.png"));
    assert_eq!(resolve_url(base, "../c.png?v=2#f").as_deref(), Some("https://example.com/a/c.png?v=2"));
    assert_eq!(resolve_url(base, "/root.png").as_deref(), Some("https://example.com/root.png"));
    assert_eq!(resolve_url(base, "//cdn.test/x.png").as_deref(), Some("https://cdn.test/x.png"));
    assert_eq!(resolve_url(base, "http://other.test/a.png").as_deref(), Some("http://other.test/a.png"));
    assert_eq!(resolve_url(base, "../../../../../x.png").as_deref(), Some("https://example.com/x.png"));
    assert_eq!(resolve_url(None, "c.png"), None);
    for refused in ["javascript:alert(1)", "blob:https://x/1", "#anchor", "data:text/html,<b>", ""] {
        assert_eq!(resolve_url(base, refused), None, "{refused}");
    }
    assert!(resolve_url(base, "data:image/png;base64,AAAA").is_some());
    assert_eq!(resolve_url(Some("file:///home/u/site/index.html"), "assets/a.png").as_deref(), Some("file:///home/u/site/assets/a.png"));
}

#[test]
fn data_urls_decode_and_bound_what_they_return() {
    assert_eq!(data_url_bytes("data:image/png;base64,aGk=").as_deref(), Some(&b"hi"[..]));
    assert_eq!(data_url_bytes("data:image/svg+xml;utf8,%3Csvg%2F%3E").as_deref(), Some(&b"<svg/>"[..]));
    assert_eq!(data_url_bytes("data:image/png;base64,@@@"), None);
    assert_eq!(data_url_bytes("https://x/y.png"), None);
}

#[test]
fn hostile_pages_and_files_are_bounded_and_never_panic() {
    for hostile in [
        "",
        "<",
        "<style>a{",
        "<div style='width: calc(((((((((((((((((((((1px)))))))))))))))))))))'>x</div>",
        "<div style='display:grid;grid-template-columns:repeat(99999,1fr)'>x</div>",
        "<div style='--a:var(--a);color:var(--a)'>x</div>",
        "<img src='data:image/png;base64,!!!'>",
        "<svg><path d='M 1e999 0 L 1 1'/></svg>",
    ] {
        let _ = convert_html(
            &WebPage { html: hostile.to_owned(), ..Default::default() },
            &WebOptions { width: Some(f32::NAN) },
            &BTreeMap::new(),
        );
        let _ = convert_svg(hostile, &SvgOptions::default());
    }
    let nested = format!("{}x{}", "<div><p>".repeat(500), "</p></div>".repeat(500));
    let converted = page(&nested, None);
    let mut count = Vec::new();
    all(&converted.tree.root, &mut count);
    assert!(count.len() <= MAX_LAYERS);
    let flood = "<div>x</div>".repeat(MAX_LAYERS + 500);
    let flooded = page(&flood, None);
    let mut count = Vec::new();
    all(&flooded.tree.root, &mut count);
    assert!(count.len() <= MAX_LAYERS + 2, "{}", count.len());
    assert!(flooded.warnings.iter().any(|warning| warning.contains("cut")), "{:?}", flooded.warnings);
    assert!(convert_html(&WebPage { html: "x".repeat(MAX_HTML_BYTES + 1), ..Default::default() }, &WebOptions::default(), &BTreeMap::new()).is_err());
}
