use super::*;
use crate::design::canvas_tests::Harness;
use crate::design::code_export::{self, CopyAs};
use eframe::egui::{Key, Modifiers};
use fc_core::kinds::Frame;
use fc_core::v2;

fn frame_with_text(harness: &mut Harness) -> Id {
    let frame = harness.create(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(200.0, 100.0));
    let name = fc_core::command::ItemUpdate {
        board: harness.app.current,
        item: frame,
        name: Some("Home".into()),
        ..Default::default()
    };
    harness.app.dispatch(Command::ItemUpdate(name)).unwrap();
    harness.app.sel.set(frame);
    harness.frame(vec![]);
    frame
}

fn presets(harness: &Harness, frame: Id) -> Vec<ExportPreset> {
    match &harness.app.doc.item(frame).unwrap().kind {
        ItemKind::Frame(data) => data.exports.clone(),
        other => panic!("not a frame: {other:?}"),
    }
}

#[test]
fn the_plus_offers_png_at_each_scale_then_svg_until_the_list_is_full() {
    let mut list = Vec::new();
    let mut offered = Vec::new();
    while let Some(next) = new_preset(&list) {
        offered.push((next.format, next.scale));
        list.push(next);
    }
    assert_eq!(offered.len(), MAX_PRESETS.min(7));
    assert_eq!(offered[0], (ExportFormat::Png, 1.0));
    assert_eq!(offered[1], (ExportFormat::Png, 2.0));
    assert_eq!(offered[6], (ExportFormat::Svg, 1.0));
    assert!(fc_core::export::preset::check(&list).is_ok(), "every offered list is one the command accepts");
}

#[test]
fn the_panel_draws_the_rows_and_writing_a_frames_presets_makes_its_files() {
    let mut harness = Harness::new("export-presets");
    let frame = frame_with_text(&mut harness);
    let wanted = vec![ExportPreset::new(ExportFormat::Png, 2.0), ExportPreset::new(ExportFormat::Svg, 1.0)];
    let command = set(&harness.app, frame, wanted.clone());
    harness.app.dispatch(command).unwrap();
    for _ in 0..3 {
        harness.frame(vec![]);
    }
    assert_eq!(presets(&harness, frame), wanted, "drawing the rows changes nothing");
    let folder = std::env::temp_dir().join(format!("fc-export-presets-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let names = write_files(&harness.app, frame, &folder).unwrap();
    assert_eq!(names, ["Home@2x.png", "Home.svg"]);
    let png = std::fs::read(folder.join("Home@2x.png")).unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert!(std::fs::read_to_string(folder.join("Home.svg")).unwrap().contains("<svg"));
    let _ = std::fs::remove_dir_all(&folder);
    let command = set(&harness.app, frame, Vec::new());
    harness.app.dispatch(command).unwrap();
    let message = write_files(&harness.app, frame, &folder).unwrap_err();
    assert!(message.contains("no export presets"), "{message}");
}

#[test]
fn only_a_selected_frame_shows_presets() {
    let mut harness = Harness::new("export-presets-selection");
    let frame = frame_with_text(&mut harness);
    assert_eq!(selected_frame(&harness.app), Some(frame));
    let rect = harness.create(ItemKind::Rect { radius: 0.0 }, v2(300.0, 0.0), v2(20.0, 20.0));
    harness.app.sel.set(rect);
    assert_eq!(selected_frame(&harness.app), None);
    harness.app.sel.clear();
    assert_eq!(selected_frame(&harness.app), None);
}

#[test]
fn copy_as_html_and_tailwind_put_the_selected_frames_page_on_the_clipboard_text() {
    let mut harness = Harness::new("copy-as-code");
    let frame = frame_with_text(&mut harness);
    let html = code_export::copy_text(&mut harness.app, CopyAs::Html).unwrap();
    assert!(html.starts_with("<!doctype html>") && html.contains("styles.css"), "{html}");
    let tailwind = code_export::copy_text(&mut harness.app, CopyAs::Tailwind).unwrap();
    assert!(tailwind.contains("cdn.tailwindcss.com"), "{tailwind}");
    harness.app.sel.clear();
    assert!(code_export::copy_text(&mut harness.app, CopyAs::Html).is_none());
    assert!(harness.app.status.contains("Select one"), "{}", harness.app.status);
    harness.app.sel.set(frame);
    harness.app.status.clear();
    harness.key(Key::C, Modifiers::COMMAND | Modifiers::ALT);
    harness.frame(vec![]);
    assert_eq!(harness.app.status, "Copied as HTML");
    harness.key(Key::C, Modifiers::COMMAND | Modifiers::ALT | Modifiers::SHIFT);
    harness.frame(vec![]);
    assert_eq!(harness.app.status, "Copied as Tailwind");
    let react = code_export::copy_text(&mut harness.app, CopyAs::React).unwrap();
    assert!(react.contains("// ---- react/Home.tsx ----") && react.contains("export function Home()"), "{react}");
    harness.key(Key::R, Modifiers::COMMAND | Modifiers::ALT | Modifiers::SHIFT);
    harness.frame(vec![]);
    assert_eq!(harness.app.status, "Copied as React");
}
