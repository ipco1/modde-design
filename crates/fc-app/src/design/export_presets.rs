//! The Export section's presets (K1.4, kit "Export" with "Add export"): a frame keeps the files it exports to, each a
//! format and a scale, and "Export <name>" writes them all to a folder. A row's edits send `frame_exports`
//! (`FrameCommand::Exports`); the files come from `fc_render::presets::render`, as the `frame_export_files` tool
//! writes them.
//!
//! The panel's row is the scale, the format and a remove button. The file name comes from the frame's name and the
//! scale (`Home@2x.png`); a suffix can be set with `frame_exports`.
// ponytail: the kit's Export section has only the header and "Add export". The row (scale, format, remove) and the
// "Export <name>" button after it follow Figma's Export section; there is no suffix field here, only in the tool.
// The export runs on the UI thread like "Export as SVG…": a screen at 4× takes a moment.

use crate::app::FrankApp;
use crate::icons::Icon;
use crate::widgets::{self, IconButtonSize, SelectOption};
use eframe::egui;
use fc_core::export::preset::{ExportFormat, ExportPreset, MAX_PRESETS, MAX_SCALE, MIN_SCALE};
use fc_core::kinds::FrameCommand;
use fc_core::kinds::frame::FrameExports;
use fc_core::project::{self, assets_dir};
use fc_core::project_info::FontSource;
use fc_core::{Command, Id, ItemKind};
use std::path::Path;

/// Width of the scale and format fields (screen points, the 4 px grid).
pub(super) const SCALE_FIELD_WIDTH: f32 = 72.0;
pub(super) const FORMAT_FIELD_WIDTH: f32 = 72.0;
/// What a drag on the scale field moves by.
pub(super) const SCALE_DRAG_SPEED: f64 = 0.05;
/// The scales "+" offers, in this order, for the first one the frame doesn't have yet.
const NEW_SCALES: [f32; 6] = [1.0, 2.0, 3.0, 4.0, 0.5, 0.25];

/// What the presets rows ask for this frame.
#[derive(Default)]
pub struct Edit {
    pub commands: Vec<Command>,
    pub wants_export: bool,
}

/// The one selected frame, section or slice: the layers that keep export presets.
pub fn selected_frame(app: &FrankApp) -> Option<Id> {
    let id = app.sel.single()?;
    matches!(app.doc.item(id)?.kind, ItemKind::Frame(_)).then_some(id)
}

/// The presets of a frame, as the model has them.
fn presets_of(app: &FrankApp, frame: Id) -> Vec<ExportPreset> {
    match app.doc.item(frame).map(|item| &item.kind) {
        Some(ItemKind::Frame(data)) => data.exports.clone(),
        _ => Vec::new(),
    }
}

fn set(app: &FrankApp, frame: Id, presets: Vec<ExportPreset>) -> Command {
    Command::Frame(FrameCommand::Exports(FrameExports { board: app.current, item: frame, presets }))
}

/// The rows of the Export section for `frame`: one per preset (scale, format, remove), then "Export <name>".
/// `wants_add` is the header's "+".
pub fn rows(app: &FrankApp, ui: &mut egui::Ui, frame: Id, wants_add: bool) -> Edit {
    let mut edit = Edit::default();
    let presets = presets_of(app, frame);
    if wants_add {
        match new_preset(&presets) {
            Some(preset) => {
                let mut added = presets.clone();
                added.push(preset);
                edit.commands.push(set(app, frame, added));
            }
            None => {
                // Every scale and format is taken: nothing more to add.
            }
        }
    }
    let mut changed = presets.clone();
    let mut removed = None;
    for (index, preset) in changed.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            let range = f64::from(MIN_SCALE)..=f64::from(MAX_SCALE);
            let mut scale = f64::from(preset.scale);
            let field = egui::DragValue::new(&mut scale).speed(SCALE_DRAG_SPEED).range(range).suffix("x");
            if widgets::drag_value(ui, field, SCALE_FIELD_WIDTH).changed() {
                preset.scale = scale as f32;
            }
            let options = [
                SelectOption { value: ExportFormat::Png, label: ExportFormat::Png.label() },
                SelectOption { value: ExportFormat::Svg, label: ExportFormat::Svg.label() },
            ];
            widgets::select(ui, ("fc-export-format", frame, index), &mut preset.format, &options, FORMAT_FIELD_WIDTH);
            if widgets::icon_button(ui, Icon::Minus, IconButtonSize::Small, false, "Remove export").clicked() {
                removed = Some(index);
            }
        });
    }
    if let Some(index) = removed {
        changed.remove(index);
    }
    if changed != presets {
        edit.commands.push(set(app, frame, changed));
    }
    if !presets.is_empty() {
        let name = app.doc.item(frame).map_or("", |item| item.name.trim());
        let label = if name.is_empty() { "Export".to_owned() } else { format!("Export {name}") };
        edit.wants_export = widgets::wide_button(ui, widgets::ButtonKind::Secondary, &label).clicked();
    }
    edit
}

/// The preset "+" adds: PNG at the first scale of [`NEW_SCALES`] the frame doesn't export yet, then SVG once.
pub fn new_preset(presets: &[ExportPreset]) -> Option<ExportPreset> {
    if presets.len() >= MAX_PRESETS {
        return None;
    }
    let is_taken = |preset: &ExportPreset| {
        presets.iter().any(|known| known.format == preset.format && known.scale == preset.scale)
    };
    let candidates = NEW_SCALES
        .into_iter()
        .map(|scale| ExportPreset::new(ExportFormat::Png, scale))
        .chain(std::iter::once(ExportPreset::new(ExportFormat::Svg, 1.0)));
    candidates.into_iter().find(|candidate| !is_taken(candidate))
}

/// "Export <name>": asks for a folder and writes every preset's file there.
pub fn export_now(app: &mut FrankApp, frame: Id) {
    let Some(folder) = rfd::FileDialog::new().set_title("Export to a folder").pick_folder() else { return };
    app.status = match write_files(app, frame, &folder) {
        Ok(names) => format!("Exported {} to {}", names.join(", "), folder.display()),
        Err(error) => error,
    };
}

/// Writes the frame's preset files into `folder` and returns their names.
pub fn write_files(app: &FrankApp, frame: Id, folder: &Path) -> Result<Vec<String>, String> {
    register_fonts(app);
    let made = fc_render::presets::render(&app.doc, frame, &assets_dir(&app.root))?;
    std::fs::create_dir_all(folder).map_err(|error| format!("Could not create {}: {error}", folder.display()))?;
    let mut names = Vec::new();
    for file in &made.files {
        let path = folder.join(&file.file_name);
        std::fs::write(&path, &file.bytes).map_err(|error| format!("Could not write {}: {error}", path.display()))?;
        names.push(file.file_name.clone());
    }
    Ok(names)
}

/// Gives the renderer the project's own copies of the fonts the board's text uses, so text draws in its family.
pub(super) fn register_fonts(app: &FrankApp) {
    let assets = project::assets_dir(&app.root);
    let used = fc_fonts::usage::families_used(&app.doc.items, &[], &[]);
    for font in &app.ws.project_info(app.current).fonts {
        if !used.contains_key(&font.family.to_lowercase()) {
            continue;
        }
        let uploaded = match &font.source {
            FontSource::Uploaded { asset } => Some(asset),
            _ => None,
        };
        for asset in font.faces.iter().map(|face| &face.asset).chain(uploaded) {
            // A font file that can't be read leaves that family on the fallback; the export still runs.
            let _ = fc_render::raster::add_asset_face(&assets, asset);
        }
    }
}

#[cfg(test)]
mod tests;
