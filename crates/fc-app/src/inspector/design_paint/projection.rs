use crate::app::FrankApp;
use crate::canvas;
use crate::icons::Icon;
use crate::inspector::design::{hint, section, section_with_action, wide_button};
use crate::widgets;
use eframe::egui;
use fc_core::design_tree::apply::UpdateOp;
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeProps, NodeRef};
use fc_core::projection::{self, MAX_DEPTH, MAX_DISTANCE, MAX_ROTATION_DEG, MIN_DISTANCE, NestedDepth, Projection};
use fc_core::{BoardId, Command, Id, Item, assets, project};
use std::ops::RangeInclusive;

/// What the effect menu offers beside the effects: the two 3D settings of a layer (kit `icon/effect/transform-3d`
/// and `icon/effect/perspective`), each checked while the layer has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DepthChoice {
    Transform3d,
    Perspective,
}

impl DepthChoice {
    pub(super) fn label(self) -> &'static str {
        match self {
            DepthChoice::Transform3d => "3D transform",
            DepthChoice::Perspective => "Perspective",
        }
    }

    pub(super) fn icon(self) -> Icon {
        match self {
            DepthChoice::Transform3d => Icon::Cube,
            DepthChoice::Perspective => Icon::Perspective,
        }
    }
}

/// The 3D rows of the effect menu for `item`, each with whether the layer already has it. A layer that can't have
/// 3D gets none; Perspective is the scene root's (`owns_depth`).
pub(super) fn depth_choices(item: &Item, owns_depth: bool) -> Vec<(DepthChoice, bool)> {
    if !projection::supports(item) {
        return Vec::new();
    }
    let mut choices = vec![(DepthChoice::Transform3d, item.projection.is_some())];
    if owns_depth {
        let has_camera = item.projection.is_some_and(|settings| settings.distance.is_some());
        choices.push((DepthChoice::Perspective, has_camera));
    }
    choices
}

/// The command a click on a 3D row sends: it adds the setting, or removes it when the row is checked.
fn depth_command(choice: DepthChoice, is_on: bool, item: &Item, board: BoardId) -> Command {
    let mut settings = item.projection.unwrap_or_default();
    match (choice, is_on) {
        (DepthChoice::Transform3d, true) => return update(board, item.id, None),
        (DepthChoice::Transform3d, false) => {}
        (DepthChoice::Perspective, true) => settings.distance = None,
        // ponytail: derive a starting camera distance from the layer's size; the mock's 800 px is not a default.
        (DepthChoice::Perspective, false) => {
            settings.distance = Some((item.transform.size.length() * 1.5).clamp(MIN_DISTANCE, MAX_DISTANCE));
        }
    }
    update(board, item.id, Some(settings))
}

/// The 3D rows in the dark effect menu: icon, name and the Beta badge, a check while the layer has the setting.
pub(super) fn add_choices(
    ui: &mut egui::Ui, item: &Item, board: BoardId, owns_depth: bool, commands: &mut Vec<Command>,
) {
    for (choice, is_on) in depth_choices(item, owns_depth) {
        let kind = if is_on { widgets::MenuRowKind::Checked } else { widgets::MenuRowKind::Unchecked };
        let row = widgets::overlay::icon_row(ui, kind, choice.icon(), choice.label(), Some(BETA));
        if row.clicked() {
            commands.push(depth_command(choice, is_on, item, board));
            ui.close();
        }
    }
}

/// The badge text of the 3D rows (`Badge/beta`).
pub(super) const BETA: &str = "Beta";

pub(super) fn sections(ui: &mut egui::Ui, item: &Item, board: BoardId, commands: &mut Vec<Command>) {
    let Some(mut settings) = item.projection else { return };
    let mut changed = false;
    let mut removed = false;
    section_with_action(ui, "3D transform · Beta", (Icon::X, "Remove 3D settings"), |ui, remove| {
        removed = remove.clicked();
        let angles = -MAX_ROTATION_DEG..=MAX_ROTATION_DEG;
        changed |= number(ui, "Rotate X", &mut settings.rotation_x_deg, angles.clone(), "°");
        changed |= number(ui, "Rotate Y", &mut settings.rotation_y_deg, angles, "°");
        changed |= number(ui, "Z position", &mut settings.z, -MAX_DEPTH..=MAX_DEPTH, " px");
        changed |= pivot(ui, "Pivot X", &mut settings.pivot.x);
        changed |= pivot(ui, "Pivot Y", &mut settings.pivot.y);
    });
    if removed {
        commands.push(update(board, item.id, None));
        return;
    }
    if let Some(distance) = &mut settings.distance {
        let mut remove_camera = false;
        section_with_action(ui, "Perspective · Beta", (Icon::X, "Remove Perspective"), |ui, remove| {
            remove_camera = remove.clicked();
            changed |= number(ui, "Distance", distance, MIN_DISTANCE..=MAX_DISTANCE, " px");
        });
        if remove_camera {
            settings.distance = None;
            changed = true;
        }
    }
    if projection::is_container(item) {
        section(ui, "Nested layers", |ui| {
            ui.horizontal(|ui| {
                changed |= ui.selectable_value(&mut settings.nested, NestedDepth::Preserve, "Preserve 3D").changed();
                changed |= ui.selectable_value(&mut settings.nested, NestedDepth::Flatten, "Flatten").changed();
            });
            hint(ui, match settings.nested {
                NestedDepth::Preserve => "Children keep their depth inside this container.",
                NestedDepth::Flatten => "Children render into a single plane before projection.",
            });
        });
    }
    if changed {
        commands.push(update(board, item.id, Some(settings)));
    }
}

fn number(ui: &mut egui::Ui, label: &str, value: &mut f32, range: RangeInclusive<f32>, suffix: &str) -> bool {
    widgets::property_row(ui, label, |ui| {
        widgets::drag_value(ui, egui::DragValue::new(value).range(range).suffix(suffix), 88.0).changed()
    })
}

fn pivot(ui: &mut egui::Ui, label: &str, value: &mut f32) -> bool {
    let mut percent = *value * 100.0;
    let changed = number(ui, label, &mut percent, 0.0..=100.0, "%");
    if changed {
        *value = percent / 100.0;
    }
    changed
}

fn update(board: BoardId, id: Id, settings: Option<Projection>) -> Command {
    Command::Design(DesignCommand::Apply(DesignApply {
        board,
        ops: vec![DesignOp::Update(UpdateOp {
            node: NodeRef::Id(id),
            props: NodeProps { projection: Some(settings), ..Default::default() },
        })],
    }))
}

pub(super) fn export_section(app: &mut FrankApp, ui: &mut egui::Ui, id: Id) {
    // ponytail: the added Pencil states use a simple inspector button; the busy/error feedback is the app status.
    let export = section(ui, "Export", |ui| wide_button(ui, "Export PNG…", true));
    if !export {
        return;
    }
    let Some(path) = rfd::FileDialog::new()
        .set_title("Export PNG")
        .add_filter("PNG", &["png"])
        .set_file_name("export.png")
        .save_file()
    else {
        return;
    };
    let assets_dir = project::assets_dir(&app.root);
    let read_asset = |id: &str| std::fs::read(assets::asset_path(&assets_dir, id)).ok();
    let font_assets: Vec<_> = app.ws.project_info(app.current).fonts.iter()
        .flat_map(|font| font.faces.iter().map(|face| face.asset.clone())).collect();
    // ponytail: synchronous file export, like the existing Design SVG action; viewport rendering is off-thread.
    let result = canvas::projection::register_fonts(&font_assets, &read_asset)
        .and_then(|()| fc_render::raster::projection::design_png(&app.doc, &[id], &read_asset, 1.0))
        .and_then(|(png, skipped)| {
            std::fs::write(&path, png.bytes).map_err(|error| error.to_string())?;
            Ok(skipped)
        });
    app.status = match result {
        Ok(skipped) if skipped.is_empty() => format!("Exported {}", path.display()),
        Ok(skipped) => format!("Exported {}. Left out {} unsupported layers.", path.display(), skipped.len()),
        Err(error) => format!("Could not export {}: {error}", path.display()),
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::{Document, ItemKind, v2};

    fn rect_item() -> Item {
        let mut doc = Document::default();
        let id = doc.add_item(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(100.0, 50.0));
        doc.item(id).unwrap().clone()
    }

    #[test]
    fn a_layer_without_3d_offers_both_rows_unchecked_and_a_nested_one_only_the_transform() {
        let item = rect_item();
        let both = [(DepthChoice::Transform3d, false), (DepthChoice::Perspective, false)];
        assert_eq!(depth_choices(&item, true), both);
        assert_eq!(depth_choices(&item, false), [(DepthChoice::Transform3d, false)]);
    }

    #[test]
    fn a_layer_with_3d_shows_its_rows_checked_and_a_click_on_a_checked_row_removes_it() {
        let mut item = rect_item();
        item.projection = Some(Projection { distance: Some(800.0), ..Projection::default() });
        assert_eq!(
            depth_choices(&item, true),
            [(DepthChoice::Transform3d, true), (DepthChoice::Perspective, true)]
        );
        let board = BoardId::default();
        let removed_camera = depth_command(DepthChoice::Perspective, true, &item, board);
        let removed_all = depth_command(DepthChoice::Transform3d, true, &item, board);
        assert_eq!(removed_all, update(board, item.id, None));
        let mut without_camera = item.projection.unwrap();
        without_camera.distance = None;
        assert_eq!(removed_camera, update(board, item.id, Some(without_camera)));
    }

    #[test]
    fn adding_perspective_derives_a_camera_distance_from_the_layer_size() {
        let item = rect_item();
        let board = BoardId::default();
        let Command::Design(DesignCommand::Apply(apply)) = depth_command(DepthChoice::Perspective, false, &item, board)
        else {
            panic!("a design command")
        };
        let DesignOp::Update(op) = &apply.ops[0] else { panic!("an update") };
        let distance = op.props.projection.unwrap().unwrap().distance.unwrap();
        assert!((MIN_DISTANCE..=MAX_DISTANCE).contains(&distance));
    }
}
