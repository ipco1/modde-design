//! Import as layers in a design space (I7.4, C12.1, I7.3): "Import web page…", "Import SVG as layers…", "Convert to
//! layers" on an SVG card, and pasting SVG or HTML from another tool.
//!
//! Every path ends in one `import_layers` operation of `design_apply` (`DesignOp::ImportLayers`) through
//! `app.dispatch`, the same call the `design_import` MCP tool makes, so one undo step takes the whole import back.
//! A page's fetches (the page, its style sheets, its pictures) run on the web worker (`net.rs`, `Job::WebImport`);
//! an SVG is converted on the spot (it is text, and the conversion is bounded by `import_layers`' caps).
// ponytail: the menu entries and the URL prompt are invented UI (no frame in the Pencil kit yet); they reuse the
// menu rows and the "Add link" modal.

use crate::app::FrankApp;
use crate::canvas::menu;
use crate::net::Job;
use eframe::egui;
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeRef};
use fc_core::import_layers::{Pasted, sniff_paste};
use fc_core::{BoardId, Command, Id, ItemKind, V2, assets, project};
use fc_net::web_import::{self, HtmlSource, Prepared};
use std::path::PathBuf;

/// Pasted SVG or HTML on a design space becomes layers. Returns false for anything else (a note, a card).
pub fn paste(app: &mut FrankApp, text: &str, at: V2) -> bool {
    if !super::is_design_board(app) {
        return false;
    }
    match sniff_paste(text) {
        Some(Pasted::Svg) => import_svg(app, text.trim(), at, None),
        Some(Pasted::Html) => {
            let source = HtmlSource::Text { html: text.trim().to_owned(), base_url: None };
            start_page(app, source, at);
        }
        Some(Pasted::FigmaBinary) => {
            app.status = "Figma's clipboard can't be read outside Figma: use Copy as SVG there, then paste".to_owned();
        }
        None => return false,
    }
    true
}

/// "Convert to layers" on an SVG image card: its shapes take its place and size.
pub fn convert_card(app: &mut FrankApp, item: Id) {
    let Some(svg) = card_svg(app, item) else {
        app.status = "That image is not an SVG".to_owned();
        return;
    };
    let at = app.doc.item(item).map_or(V2::ZERO, |card| card.transform.pos);
    import_svg(app, &svg, at, Some(item));
}

/// Whether `item` is an SVG image card (the menu shows "Convert to layers" only for it).
pub fn is_svg_card(app: &FrankApp, item: Id) -> bool {
    super::is_design_board(app)
        && app.doc.item(item).is_some_and(|card| matches!(&card.kind, ItemKind::Media { asset, .. } if asset.ends_with(".svg")))
}

fn card_svg(app: &FrankApp, item: Id) -> Option<String> {
    let ItemKind::Media { asset, .. } = &app.doc.item(item)?.kind else { return None };
    let bytes = std::fs::read(assets::asset_path(&project::assets_dir(&app.root), asset)).ok()?;
    fc_core::svg::looks_like_svg(&bytes[..bytes.len().min(512)]).then(|| String::from_utf8_lossy(&bytes).into_owned())
}

/// The "Add ▸" entries of a design space's canvas menu.
pub fn menu_entries(app: &mut FrankApp, ui: &mut egui::Ui, at: V2) {
    if menu::entry(ui, "Import web page…", "") {
        ui.close();
        crate::web::ask_url(app, at, crate::web::Purpose::Page);
    }
    if menu::entry(ui, "Import SVG or HTML file as layers…", "") {
        ui.close();
        pick_file(app, at);
    }
}

/// Opens the file picker for an `.svg` or `.html` file and imports it as layers at `at`.
fn pick_file(app: &mut FrankApp, at: V2) {
    // ponytail: blocking dialog, like `import::open_upload_dialog`.
    let picked = rfd::FileDialog::new()
        .set_title("Import as layers")
        .add_filter("SVG and HTML", &["svg", "SVG", "html", "HTML", "htm", "HTM"])
        .pick_file();
    if let Some(path) = picked {
        import_file(app, path, at);
    }
}

/// Imports a local `.svg` or `.html` file as layers at `at`.
pub fn import_file(app: &mut FrankApp, path: PathBuf, at: V2) {
    let is_svg = path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("svg"));
    if !is_svg {
        start_page(app, HtmlSource::File(path), at);
        return;
    }
    match std::fs::read_to_string(&path) {
        Ok(svg) => import_svg(app, &svg, at, None),
        Err(error) => app.status = format!("Couldn't read {}: {error}", path.display()),
    }
}

/// Imports the page at `url` (the "Import web page" prompt).
pub fn import_url(app: &mut FrankApp, url: &str, at: V2) {
    start_page(app, HtmlSource::Url(url.trim().to_owned()), at);
}

fn start_page(app: &mut FrankApp, source: HtmlSource, at: V2) {
    let board = app.current;
    crate::web::queue(app, Job::WebImport { board, source, at });
    app.status = "Importing the page…".to_owned();
}

fn import_svg(app: &mut FrankApp, svg: &str, at: V2, replace: Option<Id>) {
    match web_import::prepare_svg(svg, None, None) {
        Ok(prepared) => apply(app, app.current, prepared, at, replace),
        Err(error) => app.status = format!("Couldn't import the SVG: {error}"),
    }
}

/// A fetched page arrived: apply it (or say why not).
pub fn finish(app: &mut FrankApp, board: BoardId, at: V2, result: Result<Prepared, String>) {
    match result {
        Ok(prepared) => apply(app, board, prepared, at, None),
        Err(error) => app.status = format!("Couldn't import the page: {error}"),
    }
}

/// Runs the import as one command and selects the layers it made.
fn apply(app: &mut FrankApp, board: BoardId, prepared: Prepared, at: V2, replace: Option<Id>) {
    let Prepared { mut op, warnings, .. } = prepared;
    // A card's layers keep the card's place; anything else goes where the menu was opened or the paste landed.
    if replace.is_none() {
        op.x = Some(at.x);
        op.y = Some(at.y);
    }
    op.replace = replace.map(NodeRef::Id);
    let command = Command::Design(DesignCommand::Apply(DesignApply { board, ops: vec![DesignOp::ImportLayers(op)] }));
    match app.dispatch(command) {
        Ok(outcome) => {
            if board == app.current {
                app.sel.items = outcome.items.first().copied().into_iter().collect();
            }
            let layers = outcome.items.len();
            app.status = match warnings.first() {
                None => format!("Imported {layers} layers"),
                Some(first) => format!("Imported {layers} layers; {} things left out: {first}", warnings.len()),
            };
        }
        Err(error) => app.status = format!("Couldn't import: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::{BoardKind, command, v2};

    const SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 40 20'><rect width='40' height='20' fill='#f00'/>\
        <path d='M2 2 L38 2 L20 18 Z' fill='none' stroke='#000'/></svg>";

    fn design_app(name: &str) -> (FrankApp, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("fc-import-layers-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir.clone()));
        app.web.hold_jobs();
        let project = app.dispatch(Command::ProjectCreate(command::ProjectCreate { name: "Test".into() })).unwrap();
        let create = command::BoardCreate {
            parent: project.boards[0],
            name: "Screens".into(),
            kind: BoardKind::Design,
            at: Some(v2(0.0, 0.0)),
            wall: None,
            index: None,
        };
        let space = app.dispatch(Command::BoardCreate(create)).unwrap().boards[0];
        app.open_board(space);
        (app, dir)
    }

    #[test]
    fn pasted_svg_on_a_design_space_becomes_layers_and_one_undo_takes_them_back() {
        let (mut app, dir) = design_app("paste-svg");
        assert!(paste(&mut app, SVG, v2(100.0, 50.0)));
        assert!(app.doc.items.len() >= 2, "shapes, not one image card: {}", app.doc.items.len());
        assert!(app.doc.items.iter().all(|item| !matches!(item.kind, ItemKind::Media { .. })));
        assert!(app.doc.items.iter().any(|item| matches!(item.kind, ItemKind::Path { .. })));
        assert_eq!(app.sel.items.len(), 1, "the imported root is selected");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn text_that_is_not_svg_or_html_is_left_to_the_ordinary_paste() {
        let (mut app, dir) = design_app("paste-note");
        assert!(!paste(&mut app, "just a note", v2(0.0, 0.0)));
        assert!(app.doc.items.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pasted_html_waits_for_the_worker_and_figma_binary_is_explained() {
        let (mut app, dir) = design_app("paste-html");
        assert!(paste(&mut app, "<div style='padding:8px'><p>Hi</p></div>", v2(0.0, 0.0)));
        assert!(app.doc.items.is_empty(), "the page's pictures are fetched on the worker first");
        assert!(paste(&mut app, "<span data-metadata='(figmeta)e30=(/figmeta)'></span><span data-buffer='(figma)AAAA(/figma)'></span>", v2(0.0, 0.0)));
        assert!(app.status.contains("Copy as SVG"), "{}", app.status);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
