//! Design clipboard menus and shortcuts. Model edits go through the same commands as MCP.

use super::{has_fresh_copy, os, select_new};
use crate::app::FrankApp;
use crate::canvas::menu;
use crate::design::code_export::CopyAs;
use eframe::egui::{self, ColorImage};
use fc_core::items::ItemsCommand;
use fc_core::items::clip::design::properties::{PasteProperties, PropertyClip, PropertySection};
use fc_core::items::clip::design::{DesignPaste, Placement};
use fc_core::{Command, Document, Id, V2, project};
use std::collections::{HashMap, HashSet};
use std::thread::JoinHandle;
use std::time::Duration;
use crate::i18n::trf;

pub fn menu(app: &mut FrankApp, ui: &mut egui::Ui, at: V2) {
    let ctx = ui.ctx().clone();
    if app.sel.items.is_empty() {
        if menu::entry(ui, "Paste", "Ctrl+V") {
            ui.close();
            if has_design_clip(app) && has_fresh_copy(app) { paste_auto(app) } else { super::paste_at(app, at) }
        }
        if menu::entry(ui, "Paste here", "") {
            ui.close();
            super::paste_at(app, at);
        }
        return;
    }
    if menu::entry(ui, "Cut", "Ctrl+X") {
        ui.close();
        super::cut_selection(app, &ctx);
    }
    if menu::entry(ui, "Copy", "Ctrl+C") {
        ui.close();
        super::copy_selection(app, &ctx);
    }
    if menu::entry(ui, "Paste here", "") {
        ui.close();
        super::paste_at(app, at);
    }
    paste_selection_menu(app, ui);
    menu::submenu(ui, "Copy/paste as", true, |ui| {
        if menu::entry(ui, "Copy as SVG", "") {
            ui.close();
            crate::design::export::copy_selection(app, &ctx);
        }
        if menu::entry(ui, "Copy as PNG", "") {
            ui.close();
            copy_png(app);
        }
        for (label, id, flavour) in [
            ("Copy as HTML", "design.copy_as_html", CopyAs::Html),
            ("Copy as Tailwind", "design.copy_as_tailwind", CopyAs::Tailwind),
            ("Copy as React", "design.copy_as_react", CopyAs::React),
        ] {
            if menu::entry(ui, label, &crate::shortcuts::hint(id)) {
                ui.close();
                crate::design::code_export::request_copy(app, flavour);
            }
        }
        if app.sel.single().is_some() && menu::entry(ui, "Copy properties", "") {
            ui.close();
            copy_properties(app);
        }
        // ponytail: the full paste is also on Ctrl+Alt+V; narrower transfers live in this submenu.
        menu::submenu(ui, "Paste properties", app.clipboard_ui.properties.is_some(), |ui| {
            for (label, shortcut, section) in [
                ("All properties", "Ctrl+Alt+V", PropertySection::All),
                ("Paint", "", PropertySection::Paint),
                ("Typography", "", PropertySection::Typography),
                ("Effects", "", PropertySection::Effects),
            ] {
                if menu::entry(ui, label, shortcut) {
                    ui.close();
                    paste_properties(app, section);
                }
            }
        });
    });
    if menu::entry(ui, "Duplicate", "Ctrl+D") {
        ui.close();
        super::duplicate_selection(app);
    }
}

fn paste_selection_menu(app: &mut FrankApp, ui: &mut egui::Ui) {
    let is_copied = has_design_clip(app);
    let why_disabled = "Copy design layers first";
    if menu::entry_if(ui, is_copied, "Paste over selection", "", why_disabled) {
        ui.close();
        apply_fresh(app, Placement::Over { items: app.sel.items.clone() });
    }
    let are_frames = app.sel.items.iter().all(|id| {
        app.doc.item(*id).is_some_and(|item| fc_core::kinds::frame::is_frame(&item.kind))
    });
    if are_frames && menu::entry_if(ui, is_copied, "Paste into selected frames", "", why_disabled) {
        ui.close();
        apply_fresh(app, Placement::IntoFrames { frames: app.sel.items.clone() });
    }
    if menu::entry_if(ui, is_copied, "Paste to replace", "Ctrl+Shift+R", why_disabled) {
        ui.close();
        replace_selection(app);
    }
}

pub(super) fn paste_auto(app: &mut FrankApp) {
    let rect = app.canvas.rect;
    let viewport_center = app.canvas.cam.to_world(rect, rect.center());
    apply(app, Placement::Auto { viewport_center, selected: app.sel.items.clone() });
}

pub(super) fn has_design_clip(app: &FrankApp) -> bool {
    app.clipboard_ui.copied.as_ref().is_some_and(|copied| copied.clip.items.iter().all(|item| {
        fc_core::design_tree::node_type(&item.kind) != fc_core::design_tree::NodeType::Other && item.parent.is_none()
    }))
}

pub(super) fn paste_here(app: &mut FrankApp, at: V2) {
    apply(app, Placement::Here { at });
}

pub(super) fn replace_selection(app: &mut FrankApp) {
    if crate::design::is_design_board(app) {
        apply_fresh(app, Placement::Replace { items: app.sel.items.clone() });
    }
}

pub(super) fn cut_copied(app: &mut FrankApp) {
    let Some(copied) = &app.clipboard_ui.copied else { return };
    let items = copied.clip.items.iter().map(|item| item.id).collect::<Vec<_>>();
    let count = items.len();
    let delete = fc_core::command::ItemsDelete { board: app.current, items };
    if app.dispatch(Command::ItemsDelete(delete)).is_ok() {
        select_new(app, &Default::default());
        app.status = format!("Cut {}", super::count_text(count));
    }
}

fn apply_fresh(app: &mut FrankApp, placement: Placement) {
    if !has_design_clip(app) || !has_fresh_copy(app) {
        app.status = "Copy design layers first".into();
        return;
    }
    apply(app, placement);
}

/// The mains of this board the clip holds, when it holds nothing else: pasting those makes instances (C3.5).
fn copied_mains(app: &FrankApp) -> Option<Vec<Id>> {
    let copied = app.clipboard_ui.copied.as_ref()?;
    if copied.board != app.current || copied.clip.items.is_empty() {
        return None;
    }
    // The clip holds each main with its layers; the mains are the ones whose parent isn't in the clip.
    let held: HashSet<Id> = copied.clip.items.iter().map(|item| item.id).collect();
    let is_root = |item: &&fc_core::Item| fc_core::design_tree::tree_parent(item).is_none_or(|parent| !held.contains(&parent));
    let ids: Vec<Id> = copied.clip.items.iter().filter(is_root).map(|item| item.id).collect();
    let is_main = |id: &Id| app.doc.item(*id).is_some_and(|item| {
        fc_core::components::is_main(item) && fc_core::components::linked(item).is_none()
    });
    (!ids.is_empty() && ids.iter().all(is_main)).then_some(ids)
}

fn apply(app: &mut FrankApp, placement: Placement) {
    if !matches!(placement, Placement::Replace { .. })
        && let Some(mains) = copied_mains(app)
    {
        let at = match placement {
            Placement::Here { at } => Some(at),
            _ => None,
        };
        crate::design::component_actions::paste_as_instances(app, &mains, at);
        app.status = "Pasted instances".into();
        return;
    }
    let Some(copied) = &app.clipboard_ui.copied else { return };
    let is_replacing = matches!(placement, Placement::Replace { .. });
    let cmd = DesignPaste { board: app.current, source_board: copied.board, clip: copied.clip.clone(), placement };
    if let Ok(outcome) = app.dispatch(Command::Items(ItemsCommand::DesignPaste(cmd))) {
        if !is_replacing {
            select_new(app, &outcome);
        }
        app.status = if is_replacing { "Replaced the selection" } else { "Pasted design layers" }.into();
    }
}

fn copy_properties(app: &mut FrankApp) {
    let Some(id) = app.sel.single() else {
        app.status = "Select one layer to copy its properties".into();
        return;
    };
    match PropertyClip::copy(&app.doc, id) {
        Ok(properties) => {
            // ponytail: property copies have their own local slot, separate from the OS item/text clipboard.
            app.clipboard_ui.properties = Some(Box::new(properties));
            app.status = "Copied properties".into();
        }
        Err(error) => app.status = error.to_string(),
    }
}

pub(super) fn paste_properties(app: &mut FrankApp, section: PropertySection) {
    let Some(properties) = app.clipboard_ui.properties.clone() else {
        app.status = "Copy properties from a layer first".into();
        return;
    };
    let cmd = PasteProperties { board: app.current, items: app.sel.items.clone(), properties, section };
    if app.dispatch(Command::Items(ItemsCommand::PasteProperties(cmd))).is_ok() {
        app.status = "Pasted properties".into();
    }
}

pub(super) struct PngJob {
    worker: JoinHandle<Result<(ColorImage, usize), String>>,
    clipboard: Option<os::Fingerprint>,
}

fn copy_png(app: &mut FrankApp) {
    if app.clipboard_ui.png_job.is_some() {
        app.status = "A clipboard image is already rendering".into();
        return;
    }
    let items = app.sel.items.clone();
    let doc = render_snapshot(&app.doc, &items);
    let assets_dir = project::assets_dir(&app.root);
    let fonts = &app.ws.project_info(app.current).fonts;
    let used = fc_fonts::usage::families_used(&doc.items, &[], &[]);
    let fonts: HashSet<_> = fonts.iter().filter(|font| used.contains_key(&font.family.to_lowercase()))
        .flat_map(|font| {
            let uploaded = match &font.source {
                fc_core::project_info::FontSource::Uploaded { asset } => Some(asset),
                _ => None,
            };
            font.faces.iter().map(|face| &face.asset).chain(uploaded).cloned()
        }).collect();
    let clipboard = os::read().map(os::Fingerprint::from_content);
    let spawned = std::thread::Builder::new().name("fc-copy-design-png".into()).spawn(move || {
        for font in fonts {
            fc_render::raster::add_asset_face(&assets_dir, &font)?;
        }
        let (png, skipped) = fc_render::raster::design_png(&doc, &items, &assets_dir, 1.0)?;
        let decoded = image::load_from_memory_with_format(&png.bytes, image::ImageFormat::Png)
            .map_err(|error| format!("could not decode the rendered PNG: {error}"))?.into_rgba8();
        let image = ColorImage::from_rgba_unmultiplied([png.width as usize, png.height as usize], decoded.as_raw());
        Ok((image, skipped.len()))
    });
    match spawned {
        Ok(worker) => {
            app.clipboard_ui.png_job = Some(PngJob { worker, clipboard });
            app.status = "Rendering selection for the clipboard".into();
            app.clipboard_ui.image_job = None;
        }
        Err(error) => app.status = trf("Could not start copying as PNG: {}", &[&error]),
    }
}

/// Keep only the selected subtrees and their ancestor context for visibility.
fn render_snapshot(doc: &Document, selection: &[Id]) -> Document {
    let tree = fc_core::components::Tree::of(doc);
    let mut included = HashSet::new();
    let mut remaining = selection.to_vec();
    while let Some(id) = remaining.pop() {
        if included.insert(id) {
            remaining.extend(tree.children_of(id));
        }
    }
    let ancestors: HashMap<_, _> = doc.items.iter().filter_map(|item| {
        Some((item.id, fc_core::design_tree::tree_parent(item)?))
    }).collect();
    for &id in selection {
        let mut current = id;
        while let Some(&parent) = ancestors.get(&current) {
            if !included.insert(parent) { break; }
            current = parent;
        }
    }
    Document { items: doc.items.iter().filter(|item| included.contains(&item.id)).cloned().collect(), ..Default::default() }
}

pub(super) fn poll_png(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(job) = app.clipboard_ui.png_job.take() else { return };
    if !job.worker.is_finished() {
        app.clipboard_ui.png_job = Some(job);
        ctx.request_repaint_after(Duration::from_millis(100));
        return;
    }
    match job.worker.join() {
        Ok(Ok((image, skipped))) => {
            let is_current = match (&job.clipboard, os::read()) {
                (Some(previous), Some(now)) => previous.matches(&now),
                (None, None) => true,
                _ => false,
            };
            if !is_current {
                app.status = "Clipboard changed while rendering; PNG was not copied".into();
                return;
            }
            app.clipboard_ui.copied = None;
            ctx.copy_image(image);
            app.status = if skipped == 0 { "Copied as PNG".into() } else { format!("Copied as PNG; skipped {skipped} layers") };
        }
        Ok(Err(error)) => app.status = trf("Could not copy as PNG: {}", &[&error]),
        Err(_) => app.status = "The clipboard image worker stopped unexpectedly".into(),
    }
}
