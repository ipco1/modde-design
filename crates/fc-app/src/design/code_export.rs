//! Export → Code… (K2, K3): a window that previews the selected node as HTML, CSS, HTML with Tailwind classes or
//! React (every `.tsx` and its stylesheet), with Copy and Save folder…. The code comes from `fc_core::export::code::export`, the function the
//! `design_export_code` MCP tool runs, and the folder is written by `fc_core::assets::write_hand_off`, as there.
//!
//! Nothing here changes the board. The code is made once when the window opens (and again with Refresh), not
//! every frame.
// ponytail: the export and the folder write run on the UI thread, like the SVG export; a screen of a few hundred
// nodes takes milliseconds. Move them to a worker if a big board stalls.

use crate::app::FrankApp;
use crate::icons::Icon;
use crate::shortcuts::{Binding, Group, Keys, Scope};
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, IconButtonSize};
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};
use fc_core::export::code::{self, CodeExport};
use fc_core::variables::Palette;
use fc_core::{Id, project};

/// Size of the preview (screen points).
const WINDOW_WIDTH: f32 = 720.0;
const CODE_HEIGHT: f32 = 420.0;

/// Which output the preview shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CodeTab {
    #[default]
    Html,
    Css,
    Tailwind,
    React,
}

const TABS: [(CodeTab, &str); 4] =
    [(CodeTab::Html, "HTML"), (CodeTab::Css, "CSS"), (CodeTab::Tailwind, "Tailwind"), (CodeTab::React, "React")];

/// What "Copy as" puts on the clipboard: the whole page, as the preview's tabs show it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyAs {
    Html,
    Tailwind,
    /// Every `.tsx` file and the stylesheet, each after a `// ---- file ----` line.
    React,
}

impl CopyAs {
    fn label(self) -> &'static str {
        match self {
            CopyAs::Html => "HTML",
            CopyAs::Tailwind => "Tailwind",
            CopyAs::React => "React",
        }
    }
}

/// The open preview: which node, its code and the tab shown.
#[derive(Default)]
pub struct CodeExportState {
    shown: Option<(Id, CodeExport)>,
    tab: CodeTab,
    /// A "Copy as" a shortcut asked for; [`show`] has the egui context that copies it.
    pending_copy: Option<CopyAs>,
}

/// Ctrl+Alt+C copies the selected frame as HTML (Pencil's key); Ctrl+Alt+Shift+C as HTML with Tailwind classes;
/// Ctrl+Alt+Shift+R as React.
pub const BINDINGS: &[Binding] = &[
    Binding {
        id: "design.copy_as_html",
        name: "Copy as HTML",
        group: Group::Design,
        keys: Keys::Consume(&[KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::ALT), Key::C)]),
        scope: Scope::DesignCanvas,
        run: |app| request_copy(app, CopyAs::Html),
    },
    Binding {
        id: "design.copy_as_tailwind",
        name: "Copy as Tailwind",
        group: Group::Design,
        keys: Keys::Consume(&[KeyboardShortcut::new(
            Modifiers::COMMAND.plus(Modifiers::ALT).plus(Modifiers::SHIFT),
            Key::C,
        )]),
        scope: Scope::DesignCanvas,
        run: |app| request_copy(app, CopyAs::Tailwind),
    },
    // ponytail: the key is ours (the kit lists no shortcut for React); Ctrl+Alt+Shift+R is free in Design.
    Binding {
        id: "design.copy_as_react",
        name: "Copy as React",
        group: Group::Design,
        keys: Keys::Consume(&[KeyboardShortcut::new(
            Modifiers::COMMAND.plus(Modifiers::ALT).plus(Modifiers::SHIFT),
            Key::R,
        )]),
        scope: Scope::DesignCanvas,
        run: |app| request_copy(app, CopyAs::React),
    },
];

/// Asks for the selection to be copied as code on the next frame (the clipboard needs the egui context).
pub fn request_copy(app: &mut FrankApp, flavour: CopyAs) {
    app.design_ui.code_export.pending_copy = Some(flavour);
}

/// The code of the one selected node as the clipboard gets it, or `None` with the reason on the status line.
pub fn copy_text(app: &mut FrankApp, flavour: CopyAs) -> Option<String> {
    let export = export_selection(app)?.1;
    Some(match flavour {
        CopyAs::Html => export.html,
        CopyAs::Tailwind => export.tailwind,
        CopyAs::React => export.react_bundle(),
    })
}

/// The code export of the one selected node, with its id; the reason on the status line when there is none.
fn export_selection(app: &mut FrankApp) -> Option<(Id, CodeExport)> {
    let Some(id) = app.sel.single() else {
        app.status = "Select one frame or layer to export as code".into();
        return None;
    };
    let palette = Palette::of(&app.ws, app.current);
    let project_fonts = &app.ws.project_info(app.current).fonts;
    let assets_dir = project::assets_dir(&app.root);
    let image_size = code::asset_size_reader(assets_dir.clone());
    let read_asset = code::asset_bytes_reader(assets_dir);
    match code::export_with_assets(&app.doc, &palette, project_fonts, id, &image_size, &read_asset) {
        Ok(export) => Some((id, export)),
        Err(error) => {
            app.status = error.to_string();
            None
        }
    }
}

/// Opens the preview for the one selected node (a frame brings what is inside it).
pub fn open(app: &mut FrankApp) {
    if let Some((id, export)) = export_selection(app) {
        app.design_ui.code_export.shown = Some((id, export));
    }
}

/// Draws the preview while it is open.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    if let Some(flavour) = app.design_ui.code_export.pending_copy.take()
        && let Some(text) = copy_text(app, flavour)
    {
        ctx.copy_text(text);
        app.status = format!("Copied as {}", flavour.label());
    }
    let Some((id, _)) = &app.design_ui.code_export.shown else { return };
    let id = *id;
    let mut is_closed = false;
    let mut wants_save = false;
    let mut wants_refresh = false;
    let state = &mut app.design_ui.code_export;
    let modal = egui::Modal::new(egui::Id::unique("fc-design-code"))
        .frame(widgets::modal_frame())
        .backdrop_color(theme::overlay_scrim())
        .show(ctx, |ui| {
            ui.set_width(WINDOW_WIDTH);
            ui.horizontal(|ui| {
                let title = egui::RichText::new("Export as code").font(theme::semibold(theme::UI_LG));
                ui.label(title.color(theme::text_primary()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    is_closed = widgets::icon_button(ui, Icon::X, IconButtonSize::Small, false, "Close").clicked();
                });
            });
            ui.horizontal(|ui| {
                for (tab, label) in TABS {
                    if ui.selectable_label(state.tab == tab, label).clicked() {
                        state.tab = tab;
                    }
                }
            });
            let Some((_, export)) = &state.shown else { return };
            let react_bundle;
            let mut text = match state.tab {
                CodeTab::Html => export.html.as_str(),
                CodeTab::Css => export.css.as_str(),
                CodeTab::Tailwind => export.tailwind.as_str(),
                CodeTab::React => {
                    react_bundle = export.react_bundle();
                    react_bundle.as_str()
                }
            };
            egui::ScrollArea::both().max_height(CODE_HEIGHT).auto_shrink([false, false]).show(ui, |ui| {
                let editor = egui::TextEdit::multiline(&mut text).code_editor().desired_width(f32::INFINITY);
                ui.add(editor);
            });
            if !export.notes.is_empty() {
                let notes: Vec<&str> = export.notes.iter().map(|note| note.message.as_str()).collect();
                let text = egui::RichText::new(format!("Not carried over: {}", notes.join("; ")));
                ui.label(text.font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
            }
            ui.horizontal(|ui| {
                if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, Some(Icon::Copy), "Copy").clicked() {
                    ui.ctx().copy_text(text.to_owned());
                }
                wants_save = widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, None, "Save folder…").clicked();
                wants_refresh = widgets::button(ui, ButtonKind::Ghost, ButtonSize::Medium, None, "Refresh").clicked();
            });
        });
    if is_closed || modal.should_close() {
        app.design_ui.code_export.shown = None;
        return;
    }
    if wants_refresh {
        app.sel.set(id);
        open(app);
    }
    if wants_save {
        save(app);
    }
}

/// Asks for a folder and writes the hand-off into it: pages, stylesheet, assets and fonts.
fn save(app: &mut FrankApp) {
    let Some((_, export)) = &app.design_ui.code_export.shown else { return };
    let Some(folder) = rfd::FileDialog::new().set_title("Save code to a folder").pick_folder() else { return };
    let assets_dir = project::assets_dir(&app.root);
    app.status = match fc_core::assets::write_hand_off(&folder, &export.files(), &assets_dir) {
        Ok(()) => format!("Saved index.html, styles.css, tailwind.html and react/ in {}", folder.display()),
        Err(error) => error,
    };
}
