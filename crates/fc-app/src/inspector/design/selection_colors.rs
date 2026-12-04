//! The "Selection colors" section of the Design panel (after Figma): every distinct solid colour a selected frame,
//! group or set of layers paints with, one row each (swatch, hex, opacity). A row's picker swaps that colour for
//! another everywhere in the selection, as one `paint_replace_color` (one undo step).
//!
//! The list is read once per board revision and selection (`fc_core::selection_colors::collect` walks the board),
//! not every frame, and shows [`MAX_ROWS`] rows until "See all" is pressed.

use super::super::popover;
use super::panel::{section, wide_button};
use super::rows;
use crate::app::FrankApp;
use crate::canvas;
use crate::design::color::{self, Picked, PickerContext};
use crate::widgets::ColorFieldValue;
use eframe::egui::{self, Color32, Ui};
use fc_core::paint::{PaintCommand, PaintReplaceColor};
use fc_core::selection_colors::{self, SelectionColor};
use fc_core::{BoardId, Command, Id, Rgba};
use std::sync::Arc;

/// Rows shown before "See all N colors".
const MAX_ROWS: usize = 8;

/// What was read for a selection of a board at one revision.
#[derive(Clone)]
struct Colors {
    board: BoardId,
    revision: u64,
    items: Vec<Id>,
    list: Arc<Vec<SelectionColor>>,
    /// How many layers the selection covers, itself included.
    covered: usize,
}

fn cache_id() -> egui::Id {
    egui::Id::unique("fc-selection-colors")
}

/// The colours of the selection, read again only when the board, its revision or the selection changed.
fn colors(ctx: &egui::Context, app: &FrankApp) -> Colors {
    let cached = ctx.data(|data| data.get_temp::<Colors>(cache_id()));
    let board = app.current;
    if let Some(cached) = cached
        && cached.board == board
        && cached.revision == app.doc_revision
        && cached.items == app.sel.items
    {
        return cached;
    }
    let fresh = Colors {
        board,
        revision: app.doc_revision,
        items: app.sel.items.clone(),
        list: Arc::new(selection_colors::collect(&app.doc, &app.sel.items)),
        covered: selection_colors::covered_count(&app.doc, &app.sel.items),
    };
    ctx.data_mut(|data| data.insert_temp(cache_id(), fresh.clone()));
    fresh
}

/// The section, when the selection has content of its own (a frame, a group, several layers) that paints.
pub(super) fn section_for(app: &mut FrankApp, ui: &mut Ui) {
    let read = colors(ui.ctx(), app);
    if read.covered < 2 || read.list.is_empty() {
        return;
    }
    let page_colors = color::refresh_page_colors(ui.ctx(), &app.doc, read.board, app.doc_revision);
    let expanded_id = cache_id().with("expanded");
    let mut is_expanded = ui.data(|data| data.get_temp::<bool>(expanded_id)).unwrap_or(false);
    let mut replacement = None;
    section(ui, "Selection colors", |ui| {
        let shown = if is_expanded { read.list.len() } else { MAX_ROWS };
        for entry in read.list.iter().take(shown) {
            if let Some(to) = row(ui, entry.color, &page_colors) {
                replacement = Some((entry.color, to));
            }
        }
        if read.list.len() > MAX_ROWS {
            let label = if is_expanded { "Show fewer colors".to_owned() } else { format!("See all {} colors", read.list.len()) };
            if wide_button(ui, &label, true) {
                is_expanded = !is_expanded;
            }
        }
    });
    ui.data_mut(|data| data.insert_temp(expanded_id, is_expanded));
    if let Some((from, to)) = replacement {
        replace(app, from, to);
    }
}

/// One colour row; returns the colour the picker chose this frame.
fn row(ui: &mut Ui, color: Rgba, page_colors: &[Rgba]) -> Option<Rgba> {
    let [red, green, blue, alpha] = color.0;
    let chip = Color32::from_rgba_unmultiplied(red, green, blue, alpha);
    let hex = format!("{red:02X}{green:02X}{blue:02X}");
    let opacity_percent = Some((f32::from(alpha) / 2.55).round() as u8);
    let value = ColorFieldValue { color: chip, label: &hex, is_variable: false, opacity_percent };
    let paint_row = rows::paint_row(ui, &value, rows::PaintButtons::default());
    // A colour here is swapped for another one, so the picker has no Variables tab.
    let picker = PickerContext { id: paint_row.field.id.with("picker"), page_colors, variables: None, text_contrast: None };
    match popover(&paint_row.field, |ui| color::show(ui, &picker, color)).flatten()? {
        Picked::Color(picked) if picked != color => Some(picked),
        _ => None,
    }
}

/// Swaps `from` for `to` in the selected layers and what is inside them: the command a row's picker sends.
pub(crate) fn replace(app: &mut FrankApp, from: Rgba, to: Rgba) {
    let items = app.sel.items.clone();
    let replace = PaintReplaceColor { board: app.current, items, from, to };
    canvas::emit(app, Command::Paint(PaintCommand::ReplaceColor(replace)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme;
    use crate::widgets;
    use eframe::egui::{Pos2, Rect, vec2};
    use fc_core::command::{self, ItemStyle};
    use fc_core::kinds::Frame;
    use fc_core::{BoardKind, ItemKind, v2};

    const GREY: Rgba = Rgba::rgb(217, 217, 217);
    const RED: Rgba = Rgba::rgb(255, 0, 0);
    const PINK: Rgba = Rgba::rgb(255, 0, 128);

    struct Scene {
        ctx: egui::Context,
        app: FrankApp,
        frame: Id,
        card: Id,
        dot: Id,
        outside: Id,
    }

    /// A white frame holding a grey rect with a red stroke and a grey ellipse, plus a grey rect outside it.
    fn scene(name: &str) -> Scene {
        let dir = std::env::temp_dir().join(format!("fc-selection-colors-{}-{name}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        let project = app.dispatch(Command::ProjectCreate(command::ProjectCreate { name: "Test".into() })).unwrap();
        let space = command::BoardCreate {
            parent: project.boards[0],
            name: "Space".into(),
            kind: BoardKind::Design,
            at: None,
            wall: None,
            index: None,
        };
        let space = app.dispatch(Command::BoardCreate(space)).unwrap().boards[0];
        app.open_board(space);
        app.show_inspector = true;
        let create = |app: &mut FrankApp, kind, pos, size| {
            let board = app.current;
            let create = command::ItemCreate { board, kind, pos: Some(pos), size: Some(size), name: None, wall: None, index: None };
            app.dispatch(Command::ItemCreate(create)).unwrap().items[0]
        };
        let frame = create(&mut app, ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(400.0, 400.0));
        let card = create(&mut app, ItemKind::Rect { radius: 0.0 }, v2(0.0, -50.0), v2(100.0, 100.0));
        let dot = create(&mut app, ItemKind::Ellipse, v2(0.0, 100.0), v2(40.0, 40.0));
        let outside = create(&mut app, ItemKind::Rect { radius: 0.0 }, v2(900.0, 0.0), v2(50.0, 50.0));
        let board = app.current;
        let paint = |app: &mut FrankApp, item, fill, stroke: Option<Rgba>| {
            let width = stroke.map(|_| 4.0);
            let style = ItemStyle { board, item, fill: Some(fill), stroke, stroke_width: width, ..Default::default() };
            app.dispatch(Command::ItemStyle(style)).unwrap();
        };
        paint(&mut app, frame, Rgba::rgb(255, 255, 255), None);
        paint(&mut app, card, GREY, Some(RED));
        paint(&mut app, dot, GREY, None);
        paint(&mut app, outside, GREY, None);
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        Scene { ctx, app, frame, card, dot, outside }
    }

    /// Draws the panel docked on the right, a few frames, and returns every string painted in the last one.
    fn panel_texts(scene: &mut Scene) -> Vec<String> {
        fn collect(shape: &egui::Shape, out: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(text) => out.push(text.galley.text().to_owned()),
                egui::Shape::Vec(shapes) => shapes.iter().for_each(|inner| collect(inner, out)),
                _ => {}
            }
        }
        let mut texts = Vec::new();
        for _ in 0..4 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))),
                ..Default::default()
            };
            let app = &mut scene.app;
            let mut output = scene.ctx.run_ui(input, |ui| {
                egui::Panel::right("inspector")
                    .resizable(false)
                    .exact_size(theme::PANEL_RIGHT_WIDTH)
                    .frame(widgets::docked_frame())
                    .show(ui, |ui| crate::inspector::show(app, ui));
            });
            output.textures_delta.clear(); // no renderer in tests
            texts.clear();
            output.shapes.iter().for_each(|clipped| collect(&clipped.shape, &mut texts));
        }
        texts
    }

    #[test]
    fn a_frame_shows_the_colours_inside_it_and_a_lone_shape_does_not() {
        let mut scene = scene("section");
        scene.app.sel.set(scene.frame);
        let texts = panel_texts(&mut scene);
        assert!(texts.iter().any(|text| text == "Selection colors"), "{texts:?}");
        for hex in ["FFFFFF", "D9D9D9", "FF0000"] {
            assert!(texts.iter().any(|text| text == hex), "{hex} in {texts:?}");
        }
        scene.app.sel.set(scene.dot);
        let texts = panel_texts(&mut scene);
        assert!(!texts.iter().any(|text| text == "Selection colors"), "a lone shape has its Fill section: {texts:?}");
    }

    #[test]
    fn a_big_selection_lists_a_few_rows_and_offers_all_of_them() {
        let mut scene = scene("many");
        let board = scene.app.current;
        for shade in 0..20u8 {
            let create = command::ItemCreate {
                board,
                kind: ItemKind::Rect { radius: 0.0 },
                pos: Some(v2(f32::from(shade) * 10.0 - 100.0, 0.0)),
                size: Some(v2(8.0, 8.0)),
                name: None,
                wall: None,
                index: None,
            };
            let rect = scene.app.dispatch(Command::ItemCreate(create)).unwrap().items[0];
            let style = ItemStyle { board, item: rect, fill: Some(Rgba::rgb(shade, 40, 40)), ..Default::default() };
            scene.app.dispatch(Command::ItemStyle(style)).unwrap();
        }
        scene.app.sel.set(scene.frame);
        let texts = panel_texts(&mut scene);
        let rows = texts.iter().filter(|text| text.len() == 6 && text.chars().all(|ch| ch.is_ascii_hexdigit())).count();
        // The frame's own Fill row shows its hex too.
        assert_eq!(rows, MAX_ROWS + 1, "{texts:?}");
        assert!(texts.iter().any(|text| text.starts_with("See all ") && text.ends_with(" colors")), "{texts:?}");
    }

    #[test]
    fn a_row_replaces_its_colour_in_the_selection_only_and_one_undo_takes_it_back() {
        let mut scene = scene("replace");
        scene.app.sel.set(scene.frame);
        scene.app.commit_history();
        replace(&mut scene.app, GREY, PINK);
        scene.app.commit_history();
        let colour_of = |app: &FrankApp, id| app.doc.item(id).unwrap().style.fill;
        assert_eq!(colour_of(&scene.app, scene.card), PINK);
        assert_eq!(colour_of(&scene.app, scene.dot), PINK);
        assert_eq!(colour_of(&scene.app, scene.outside), GREY, "a layer outside the frame keeps its colour");
        assert_eq!(scene.app.doc.item(scene.card).unwrap().style.stroke, RED);
        scene.app.undo();
        assert_eq!(colour_of(&scene.app, scene.card), GREY);
        assert_eq!(colour_of(&scene.app, scene.dot), GREY, "one undo step restores every layer");
    }
}
