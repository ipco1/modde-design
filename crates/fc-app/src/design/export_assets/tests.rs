use super::*;
use crate::design::canvas_tests::Harness;
use fc_core::command::Command;
use fc_core::design_tree::{DesignApply, DesignCommand};
use serde_json::json;

/// A `Home` frame with an icon, a logo frame and a text, selected.
fn home(harness: &mut Harness) -> Id {
    let node = json!({ "type": "frame", "key": "home", "name": "Home", "width": 300, "height": 200,
        "layout": "vertical", "children": [
        { "type": "text", "name": "Title", "text": "Hi" },
        { "type": "icon", "name": "Cart", "icon": "house", "color": "#18181B" },
        { "type": "frame", "name": "Logo", "width": 40, "height": 40, "children": [
            { "type": "rect", "name": "Mark", "width": 20, "height": 20, "fill": "#F25B02" }
        ]}
    ]});
    let board = harness.app.current;
    let apply: DesignApply =
        serde_json::from_value(json!({ "board": board, "ops": [{ "op": "insert", "node": node }] })).unwrap();
    let names = harness.app.dispatch(Command::Design(DesignCommand::Apply(apply))).unwrap().names;
    harness.app.sel.set(names["home"]);
    harness.frame(vec![]);
    names["home"]
}

#[test]
fn the_section_lists_the_frames_images_and_logos_and_is_drawn_only_when_there_are_some() {
    let mut harness = Harness::new("export-assets-list");
    let frame = home(&mut harness);
    let ctx = harness.ctx.clone();
    assert!(has_assets(&harness.app, &ctx, frame));
    let state: ListState = ctx.data_mut(|data| data.get_temp(memory_id())).unwrap();
    let names: Vec<&str> = state.assets.iter().map(|asset| asset.name.as_str()).collect();
    assert_eq!(names, ["Cart", "Logo"]);
    assert_eq!(state.presets, assets_list::default_presets());
    // A frame with nothing to export shows no section.
    let empty = harness.create(fc_core::ItemKind::Frame(fc_core::kinds::Frame::default()), fc_core::v2(600.0, 0.0), fc_core::v2(80.0, 80.0));
    assert!(!has_assets(&harness.app, &ctx, empty));
}

#[test]
fn writing_a_frames_assets_makes_a_file_per_preset_that_fits_each_layer() {
    let mut harness = Harness::new("export-assets-write");
    let frame = home(&mut harness);
    let folder = std::env::temp_dir().join(format!("fc-export-assets-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let names = write_files(&harness.app, frame, &assets_list::default_presets(), &folder).unwrap();
    assert_eq!(
        names,
        ["Cart.png", "Cart@2x.png", "Cart.svg", "Logo.png", "Logo@2x.png", "Logo.svg"],
        "artwork takes every preset"
    );
    let png = std::fs::read(folder.join("Cart@2x.png")).unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert!(std::fs::read_to_string(folder.join("Logo.svg")).unwrap().contains("<svg"));
    let twice = [ExportPreset::new(ExportFormat::Png, 1.0), ExportPreset::new(ExportFormat::Png, 1.0)];
    assert!(write_files(&harness.app, frame, &twice, &folder).is_err(), "two sizes writing one file are refused");
    let _ = std::fs::remove_dir_all(&folder);
}
