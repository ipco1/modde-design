//! Right-hand inspector: content, style, transform (+ keyframe toggles).

use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{self, RichText};
use fc_core::{Id, ItemKind, Prop};

pub fn show(app: &mut FrankApp, ui: &mut egui::Ui) {
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(6.0);
        if let Some(link) = app.sel.link {
            link_panel(app, ui, link);
        } else if let Some(id) = app.sel.single() {
            item_panel(app, ui, id);
        } else if !app.sel.items.is_empty() {
            ui.heading(format!("{} items", app.sel.items.len()));
            ui.horizontal(|ui| {
                if ui.button("Duplicate").clicked() {
                    app.duplicate_selection();
                }
                if ui.button("Delete").clicked() {
                    app.delete_selection();
                }
            });
        } else {
            board_panel(app, ui);
        }
    });
}

fn board_panel(app: &mut FrankApp, ui: &mut egui::Ui) {
    ui.heading("Board");
    ui.label(RichText::new(format!(
        "{} items · {} links · {} animated tracks",
        app.doc.items.len(),
        app.doc.links.len(),
        app.doc.timeline.tracks.len()
    ))
    .color(theme::TEXT_DIM));
    ui.add_space(8.0);
    ui.label(RichText::new("How the pieces fit").strong());
    for (who, what) in [
        ("Milanote", "Notes (N): double-click the canvas, type, drag around."),
        ("Storyflow", "Scenes (S) + Connect (C). Drop a link on empty space to branch. ▶ Play story."),
        ("Pen", "Rectangle (R), Ellipse (O), Pen (P), Text (T). Resize and rotate with handles."),
        ("Motion", "Toggle ◆ next to a property, or turn on ⏺ Record and move things at different times."),
    ] {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(who).color(theme::PUMPKIN).strong());
            ui.label(what);
        });
    }
    ui.add_space(8.0);
    ui.label(RichText::new("Shortcuts").strong());
    ui.label(
        "Space play/pause · Home rewind · F fit · Del delete\nCtrl+D duplicate · Ctrl+Z/Ctrl+Shift+Z undo/redo\nCtrl+S save · Ctrl+O open · Middle-drag pan · Ctrl+scroll zoom",
    );
}

fn link_panel(app: &mut FrankApp, ui: &mut egui::Ui, id: Id) {
    let name = |i: Id| app.doc.item(i).map(|x| x.name.clone()).unwrap_or_default();
    let Some(link) = app.doc.links.iter().find(|l| l.id == id) else { return };
    let (from, to) = (name(link.from), name(link.to));
    ui.heading("Link");
    ui.label(format!("{from}  ➡  {to}"));
    ui.add_space(6.0);
    ui.label("Choice label");
    if let Some(link) = app.doc.links.iter_mut().find(|l| l.id == id) {
        ui.text_edit_singleline(&mut link.label);
    }
    ui.add_space(6.0);
    if ui.button("Delete link").clicked() {
        app.doc.remove_link(id);
        app.sel.link = None;
    }
}

fn item_panel(app: &mut FrankApp, ui: &mut egui::Ui, id: Id) {
    let time = app.time;
    let record = app.record;
    let Some(item) = app.doc.item_mut(id) else { return };

    ui.horizontal(|ui| {
        ui.label(RichText::new(item.kind.label()).color(theme::PUMPKIN).strong());
        ui.text_edit_singleline(&mut item.name);
    });
    ui.add_space(6.0);

    egui::CollapsingHeader::new("Content").default_open(true).show(ui, |ui| match &mut item.kind {
        ItemKind::Note { text } => {
            ui.add(egui::TextEdit::multiline(text).desired_rows(4).desired_width(f32::INFINITY));
        }
        ItemKind::Scene { title, body } => {
            ui.text_edit_singleline(title);
            ui.add(egui::TextEdit::multiline(body).desired_rows(4).desired_width(f32::INFINITY));
        }
        ItemKind::Text { text, font_size } => {
            ui.add(egui::TextEdit::multiline(text).desired_rows(2).desired_width(f32::INFINITY));
            ui.add(egui::Slider::new(font_size, 6.0..=160.0).text("size"));
        }
        ItemKind::Rect { radius } => {
            ui.add(egui::Slider::new(radius, 0.0..=120.0).text("corner radius"));
        }
        ItemKind::Ellipse => {
            ui.label("Ellipse");
        }
        ItemKind::Path { points, closed } => {
            ui.label(format!("{} points", points.len()));
            ui.checkbox(closed, "Closed");
        }
        ItemKind::Media { caption, .. } => {
            ui.add(egui::TextEdit::singleline(caption).hint_text("caption"));
        }
        ItemKind::Wall { title } => {
            ui.text_edit_singleline(title);
        }
        ItemKind::BoardRef { .. } => {
            ui.label("Double-click the card to open this board.");
        }
    });

    egui::CollapsingHeader::new("Style").default_open(true).show(ui, |ui| {
        egui::Grid::new("style").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            ui.label("Fill");
            ui.color_edit_button_srgba_unmultiplied(&mut item.style.fill.0);
            ui.end_row();
            ui.label("Stroke");
            ui.horizontal(|ui| {
                ui.color_edit_button_srgba_unmultiplied(&mut item.style.stroke.0);
                ui.add(egui::DragValue::new(&mut item.style.stroke_width).speed(0.2).range(0.0..=40.0));
            });
            ui.end_row();
            if matches!(item.kind, ItemKind::Note { .. } | ItemKind::Scene { .. } | ItemKind::Text { .. }) {
                ui.label("Text");
                ui.color_edit_button_srgba_unmultiplied(&mut item.style.text_color.0);
                ui.end_row();
            }
        });
    });

    egui::CollapsingHeader::new("Transform").default_open(true).show(ui, |ui| {
        if let Some(item) = app.doc.item_mut(id)
            && !matches!(item.kind, ItemKind::Text { .. })
        {
            let size = &mut item.transform.size;
            ui.horizontal(|ui| {
                ui.label("W");
                ui.add(egui::DragValue::new(&mut size.x).speed(1.0).range(4.0..=10_000.0));
                ui.label("H");
                ui.add(egui::DragValue::new(&mut size.y).speed(1.0).range(4.0..=10_000.0));
            });
        }
        ui.label(RichText::new("◆ = keyframe at playhead").small().color(theme::TEXT_DIM));
        egui::Grid::new("transform").num_columns(3).spacing([8.0, 4.0]).show(ui, |ui| {
            for prop in Prop::ALL {
                prop_row(app, ui, id, prop, time, record);
                ui.end_row();
            }
        });
    });

    if let Some(ItemKind::Scene { .. }) = app.doc.item(id).map(|i| &i.kind) {
        egui::CollapsingHeader::new("Choices").default_open(true).show(ui, |ui| {
            let targets: Vec<(Id, String)> = app
                .doc
                .outgoing(id)
                .map(|l| (l.id, app.doc.item(l.to).map(|i| i.name.clone()).unwrap_or_default()))
                .collect();
            if targets.is_empty() {
                ui.label(RichText::new("Use Connect (C) or the green + handle to add choices.").color(theme::TEXT_DIM));
            }
            for (link_id, target) in targets {
                ui.horizontal(|ui| {
                    if let Some(l) = app.doc.links.iter_mut().find(|l| l.id == link_id) {
                        ui.add(egui::TextEdit::singleline(&mut l.label).hint_text("choice text").desired_width(130.0));
                    }
                    ui.label(format!("➡ {target}"));
                    if ui.small_button("🗑").clicked() {
                        app.doc.remove_link(link_id);
                    }
                });
            }
        });
    }

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if ui.button("⬆ Forward").clicked() {
            app.doc.reorder(id, 1);
        }
        if ui.button("⬇ Back").clicked() {
            app.doc.reorder(id, -1);
        }
    });
    ui.horizontal(|ui| {
        if ui.button("Duplicate").clicked() {
            app.duplicate_selection();
        }
        if ui.button(RichText::new("Delete").color(theme::BLOOD)).clicked() {
            app.delete_selection();
        }
    });
}

fn prop_row(app: &mut FrankApp, ui: &mut egui::Ui, id: Id, prop: Prop, time: f32, record: bool) {
    let Some(item) = app.doc.item(id) else { return };
    let value = app.doc.transform_at(item, time).get(prop);
    let track = app.doc.timeline.track(id, prop);
    let animated = track.is_some();
    let has_key = track.and_then(|t| t.key_at(time)).is_some();

    ui.label(prop.label());
    let mut shown = match prop {
        Prop::Rotation => value.to_degrees(),
        Prop::Opacity => value * 100.0,
        _ => value,
    };
    let drag = match prop {
        Prop::X | Prop::Y => egui::DragValue::new(&mut shown).speed(1.0).fixed_decimals(0),
        Prop::Rotation => egui::DragValue::new(&mut shown).speed(1.0).suffix("°").fixed_decimals(1),
        Prop::Scale => egui::DragValue::new(&mut shown).speed(0.01).range(0.01..=50.0).fixed_decimals(2),
        Prop::Opacity => egui::DragValue::new(&mut shown).speed(1.0).range(0.0..=100.0).suffix("%").fixed_decimals(0),
    };
    if ui.add(drag).changed() {
        let v = match prop {
            Prop::Rotation => shown.to_radians(),
            Prop::Opacity => shown / 100.0,
            _ => shown,
        };
        app.doc.set_prop(id, prop, v, time, record);
    }

    let (icon, col) = match (has_key, animated) {
        (true, _) => ("◆", theme::PUMPKIN),
        (false, true) => ("◇", theme::PUMPKIN),
        (false, false) => ("◇", theme::TEXT_DIM),
    };
    let tip = if has_key { "Remove keyframe" } else { "Add keyframe at playhead" };
    if ui.add(egui::Button::new(RichText::new(icon).color(col)).frame(false)).on_hover_text(tip).clicked() {
        if has_key {
            app.doc.timeline.remove_key(id, prop, time);
        } else {
            app.doc.timeline.set_key(id, prop, time, value);
        }
    }
}
