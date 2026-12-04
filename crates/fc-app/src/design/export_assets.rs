//! The "Export assets" section of the Design panel (K1.4, kit G-02): for the selected frame, the list of its images
//! and logos with the size and format of the files they leave as, and one button that writes them all to a folder.
//! The list and the files come from `fc_core::export::assets_list` and `fc_render::presets::render_assets`, as the
//! `design_export_assets` tool runs them.
//!
//! The presets are the panel's own, one set for the whole list, kept for the session (egui memory) and starting at
//! `assets_list::default_presets`: they describe this export, not the frame, so nothing here changes the board.
//! The list is made again only when the board changes (`doc_revision`) or another frame is selected, never every
//! frame of the UI.
// ponytail: one preset set for every asset, as the kit's G-02 shows one "scale + format" row under the list; per
// asset sizes (a logo at 512, a photo at 2x) would need a per-layer store. The tool takes the same one set.
// ponytail: the list shows its first rows only (`MAX_ROWS`), the export writes all of them.

use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ButtonKind, IconButtonSize, SelectOption};
use eframe::egui;
use fc_core::Id;
use fc_core::export::assets_list::{self, ExportAsset};
use fc_core::export::preset::{ExportFormat, ExportPreset};
use fc_core::project::assets_dir;
use std::path::Path;

use super::export_presets::{FORMAT_FIELD_WIDTH, SCALE_DRAG_SPEED, SCALE_FIELD_WIDTH, new_preset, register_fonts};

/// Rows of the list drawn before "and N more".
const MAX_ROWS: usize = 8;

/// The list of one frame as of one revision of the board, and the presets chosen for it.
#[derive(Clone)]
struct ListState {
    frame: Id,
    revision: u64,
    assets: Vec<ExportAsset>,
    presets: Vec<ExportPreset>,
}

fn memory_id() -> egui::Id {
    egui::Id::unique("fc-design-export-assets")
}

/// The state for `frame`, with the list made again when the board changed. A new frame starts with the default
/// presets.
fn state_of(app: &FrankApp, ctx: &egui::Context, frame: Id) -> ListState {
    let known: Option<ListState> = ctx.data_mut(|data| data.get_temp(memory_id()));
    let mut state = known.filter(|state| state.frame == frame).unwrap_or_else(|| ListState {
        frame,
        revision: u64::MAX,
        assets: Vec::new(),
        presets: assets_list::default_presets(),
    });
    if state.revision != app.doc_revision {
        state.assets = assets_list::list(&app.doc, frame).unwrap_or_default();
        state.revision = app.doc_revision;
        ctx.data_mut(|data| data.insert_temp(memory_id(), state.clone()));
    }
    state
}

/// Whether `frame` has anything to list: the section is drawn only then.
pub fn has_assets(app: &FrankApp, ctx: &egui::Context, frame: Id) -> bool {
    !state_of(app, ctx, frame).assets.is_empty()
}

/// The rows of the section: the assets, the presets (scale, format, remove, add) and "Export N assets". Returns
/// the presets when that button was clicked.
pub fn rows(app: &FrankApp, ui: &mut egui::Ui, frame: Id) -> Option<Vec<ExportPreset>> {
    let mut state = state_of(app, ui.ctx(), frame);
    for asset in state.assets.iter().take(MAX_ROWS) {
        ui.horizontal(|ui| {
            let name = egui::RichText::new(&asset.name).font(theme::regular(theme::UI_SM)).color(theme::text_primary());
            ui.add(egui::Label::new(name).truncate());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let detail = format!("{} · {}×{}", asset.kind.label(), asset.size.x.round(), asset.size.y.round());
                let detail = egui::RichText::new(detail).font(theme::regular(theme::UI_SM)).color(theme::text_secondary());
                ui.label(detail);
            });
        });
    }
    if state.assets.len() > MAX_ROWS {
        let more = format!("and {} more", state.assets.len() - MAX_ROWS);
        ui.label(egui::RichText::new(more).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
    }
    let mut changed = false;
    let mut removed = None;
    for (index, preset) in state.presets.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            let range = f64::from(fc_core::export::preset::MIN_SCALE)..=f64::from(fc_core::export::preset::MAX_SCALE);
            let mut scale = f64::from(preset.scale);
            let field = egui::DragValue::new(&mut scale).speed(SCALE_DRAG_SPEED).range(range).suffix("x");
            if widgets::drag_value(ui, field, SCALE_FIELD_WIDTH).changed() {
                preset.scale = scale as f32;
                changed = true;
            }
            let options = [
                SelectOption { value: ExportFormat::Png, label: ExportFormat::Png.label() },
                SelectOption { value: ExportFormat::Svg, label: ExportFormat::Svg.label() },
            ];
            let id = ("fc-export-assets-format", frame, index);
            changed |= widgets::select(ui, id, &mut preset.format, &options, FORMAT_FIELD_WIDTH).changed();
            if widgets::icon_button(ui, Icon::Minus, IconButtonSize::Small, false, "Remove size").clicked() {
                removed = Some(index);
            }
        });
    }
    if let Some(index) = removed {
        state.presets.remove(index);
        changed = true;
    }
    if let Some(preset) = new_preset(&state.presets)
        && widgets::wide_button(ui, ButtonKind::Ghost, "Add size").clicked()
    {
        state.presets.push(preset);
        changed = true;
    }
    if changed {
        let saved = state.clone();
        ui.ctx().data_mut(|data| data.insert_temp(memory_id(), saved));
    }
    let count = state.assets.len();
    let label = if count == 1 { "Export 1 asset".to_owned() } else { format!("Export {count} assets") };
    // Two sizes that would write the same file (the same scale twice) can't be exported: the button says why.
    let problem = fc_core::export::preset::check(&state.presets).err();
    let response = ui.add_enabled_ui(problem.is_none() && !state.presets.is_empty(), |ui| {
        widgets::wide_button(ui, ButtonKind::Secondary, &label)
    });
    if let Some(problem) = problem {
        ui.label(egui::RichText::new(problem.0).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
    }
    response.inner.clicked().then_some(state.presets)
}

/// "Export N assets": asks for a folder and writes every asset's files there.
pub fn export_now(app: &mut FrankApp, frame: Id, presets: &[ExportPreset]) {
    let Some(folder) = rfd::FileDialog::new().set_title("Export assets to a folder").pick_folder() else { return };
    app.status = match write_files(app, frame, presets, &folder) {
        Ok(written) => format!("Exported {} files to {}", written.len(), folder.display()),
        Err(error) => error,
    };
}

/// Writes the files of every image and logo of `frame` into `folder` and returns their names.
pub fn write_files(app: &FrankApp, frame: Id, presets: &[ExportPreset], folder: &Path) -> Result<Vec<String>, String> {
    let assets = assets_list::list(&app.doc, frame).map_err(|error| error.0)?;
    register_fonts(app);
    let made = fc_render::presets::render_assets(&app.doc, &assets, presets, &assets_dir(&app.root))?;
    std::fs::create_dir_all(folder).map_err(|error| format!("Could not create {}: {error}", folder.display()))?;
    let mut names = Vec::new();
    for file in &made.files {
        let path = folder.join(&file.file_name);
        std::fs::write(&path, &file.bytes).map_err(|error| format!("Could not write {}: {error}", path.display()))?;
        names.push(file.file_name.clone());
    }
    Ok(names)
}

#[cfg(test)]
mod tests;
