//! Text styles made, edited and deleted from the Assets tab, headless: the commands the tab sends, and the tab
//! drawing with a style listed (E12.2, H1.2, H1.5, H1.7).

use super::canvas_tests::Harness;
use super::styles::{bind_command, create, delete_command, edit_command};
use super::LeftTab;
use fc_core::variables::TextStyleSpec;
use fc_core::{Id, ItemKind, v2};

fn label(harness: &mut Harness, text: &str, size: f32, at: f32) -> Id {
    let kind = ItemKind::Text { text: text.into(), font_size: size };
    harness.create(kind, v2(at, 0.0), v2(80.0, 20.0))
}

fn size_of(harness: &Harness, id: Id) -> f32 {
    match harness.app.doc.item(id).unwrap().kind {
        ItemKind::Text { font_size, .. } => font_size,
        _ => panic!("a text"),
    }
}

fn style_names(harness: &Harness) -> Vec<String> {
    let names = harness.app.ws.project_info(harness.app.current).text_styles.iter();
    names.map(|style| style.name.clone()).collect()
}

#[test]
fn plus_makes_a_style_from_the_selected_text_binds_it_and_edits_reach_every_text() {
    let mut harness = Harness::new("styles-create");
    let title = label(&mut harness, "Title", 28.0, -100.0);
    let other = label(&mut harness, "Other", 12.0, 100.0);
    assert!(create(&mut harness.app, "heading", &[title, other]));
    assert_eq!(style_names(&harness), vec!["heading"]);
    let style = harness.app.ws.project_info(harness.app.current).text_styles[0].clone();
    assert_eq!(style.font_size, 28.0, "taken from the first text");
    assert_eq!(size_of(&harness, other), 28.0, "the second text is bound and follows");
    let board = harness.app.current;
    let change = TextStyleSpec { name: "heading".into(), font_size: Some(40.0), ..Default::default() };
    harness.app.dispatch(edit_command(board, change)).unwrap();
    assert_eq!((size_of(&harness, title), size_of(&harness, other)), (40.0, 40.0));
}

#[test]
fn a_style_with_no_text_selected_gets_the_defaults_and_a_bad_name_is_refused() {
    let mut harness = Harness::new("styles-defaults");
    assert!(create(&mut harness.app, "body", &[]));
    let style = harness.app.ws.project_info(harness.app.current).text_styles[0].clone();
    assert_eq!((style.font_size, style.font_family), (14.0, None));
    assert!(!create(&mut harness.app, "bad name", &[]), "the command refuses a name with a space");
    assert_eq!(style_names(&harness), vec!["body"]);
}

#[test]
fn deleting_a_style_leaves_the_texts_as_they_were() {
    let mut harness = Harness::new("styles-delete");
    let title = label(&mut harness, "Title", 28.0, 0.0);
    assert!(create(&mut harness.app, "heading", &[title]));
    let board = harness.app.current;
    harness.app.dispatch(delete_command(board, "heading")).unwrap();
    assert!(style_names(&harness).is_empty());
    assert_eq!(size_of(&harness, title), 28.0);
    let again = TextStyleSpec { name: "heading".into(), font_size: Some(60.0), ..Default::default() };
    harness.app.dispatch(edit_command(board, again)).unwrap();
    assert_eq!(size_of(&harness, title), 28.0, "a new style of that name doesn't take the text over");
    harness.app.dispatch(bind_command(board, "heading", &[title])).unwrap();
    assert_eq!(size_of(&harness, title), 60.0, "binding again does");
}

#[test]
fn the_assets_tab_draws_with_a_style_listed() {
    let mut harness = Harness::new("styles-tab");
    let title = label(&mut harness, "Title", 28.0, 0.0);
    assert!(create(&mut harness.app, "heading", &[title]));
    harness.app.design_ui.left_tab = LeftTab::Assets;
    for _ in 0..3 {
        harness.frame(vec![]);
    }
    assert_eq!(style_names(&harness), vec!["heading"], "drawing the tab changes no style");
}
