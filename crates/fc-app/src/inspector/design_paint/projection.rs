use crate::app::FrankApp;
use crate::canvas;
use crate::icons::Icon;
use crate::inspector::{hint, inset, section, wide_button};
use crate::widgets::{self, IconButtonSize};
use eframe::egui;
use fc_core::design_tree::apply::UpdateOp;
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeProps, NodeRef};
use fc_core::projection::{self, MAX_DEPTH, MAX_DISTANCE, MAX_ROTATION_DEG, MIN_DISTANCE, NestedDepth, Projection};
use fc_core::{BoardId, Command, Id, Item, assets, project};
use std::ops::RangeInclusive;

pub(super) fn add_choices(
    ui: &mut egui::Ui, item: &Item, board: BoardId, owns_depth: bool, commands: &mut Vec<Command>,
) {
    if !projection::supports(item) {
        return;
    }
    // ponytail: use the existing effects popup with a text marker until the shared Beta badge is available.
    if item.projection.is_none() && ui.button("3D transform · Beta").clicked() {
        commands.push(update(board, item.id, Some(Projection::default())));
        ui.close();
    }
    let mut settings = item.projection.unwrap_or_default();
    if owns_depth && settings.distance.is_none() && ui.button("Perspective · Beta").clicked() {
        // ponytail: derive a starting camera distance from the layer's size; the mock's 800 px is not a default.
        settings.distance = Some((item.transform.size.length() * 1.5).clamp(MIN_DISTANCE, MAX_DISTANCE));
        commands.push(update(board, item.id, Some(settings)));
        ui.close();
    }
}

pub(super) fn sections(ui: &mut egui::Ui, item: &Item, board: BoardId, commands: &mut Vec<Command>) {
    let Some(mut settings) = item.projection else { return };
    let mut changed = false;
    let mut removed = false;
    inset(ui, |ui| {
        removed = header(ui, "3D transform", "Remove 3D settings");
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
        let remove_camera = inset(ui, |ui| {
            let remove = header(ui, "Perspective", "Remove Perspective");
            changed |= number(ui, "Distance", distance, MIN_DISTANCE..=MAX_DISTANCE, " px");
            remove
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

fn header(ui: &mut egui::Ui, title: &str, remove_hint: &str) -> bool {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(title).strong());
        ui.weak("Beta");
        widgets::icon_button(ui, Icon::X, IconButtonSize::Small, false, remove_hint).clicked()
    }).inner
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
