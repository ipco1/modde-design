//! Right-hand inspector: content, style, transform (+ keyframe toggles).
//!
//! MCP parity: widgets never bind to model fields. Each widget edits a local copy of the
//! current value (read fresh every frame) and, when it changes, the panel emits the matching
//! `fc_core::Command` through `app.dispatch`. `apply` is synchronous, so the next frame reads
//! back what the user typed; undo steps are still only committed when the user is at rest.

use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{self, RichText};
use fc_core::command::{self, Order};
use fc_core::{BoardId, Command, Id, ItemKind, Prop, Rgba, v2};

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
    let board = app.current;
    let name = |end: fc_core::link::Endpoint| end.item_id().and_then(|i| app.doc.item(i)).map(|x| x.name.clone()).unwrap_or_default();
    let Some(link) = app.doc.links.iter().find(|l| l.id == id) else { return };
    let (from, to, mut label) = (name(link.from), name(link.to), link.label.clone());
    ui.heading("Link");
    ui.label(format!("{from}  ➡  {to}"));
    ui.add_space(6.0);
    ui.label("Choice label");
    if ui.text_edit_singleline(&mut label).changed() {
        let _ = app.dispatch(Command::LinkUpdate(command::LinkUpdate { board, link: id, label }));
    }
    ui.add_space(6.0);
    if ui.button("Delete link").clicked() {
        let _ = app.dispatch(Command::LinkDelete(command::LinkDelete { board, link: id }));
        app.sel.link = None;
    }
}

/// An `ItemUpdate` for `item` with no fields set.
fn update(board: BoardId, item: Id) -> command::ItemUpdate {
    command::ItemUpdate { board, item, ..Default::default() }
}

fn style(board: BoardId, item: Id) -> command::ItemStyle {
    command::ItemStyle { board, item, ..Default::default() }
}

fn item_panel(app: &mut FrankApp, ui: &mut egui::Ui, id: Id) {
    // A copy of the item as it is now: widgets edit locals and emit commands, never the model.
    let Some(item) = app.doc.item(id).cloned() else { return };
    let board = app.current;
    let mut cmds: Vec<Command> = Vec::new();

    ui.horizontal(|ui| {
        ui.label(RichText::new(item.kind.label()).color(theme::PUMPKIN).strong());
        let is_board = matches!(item.kind, ItemKind::BoardRef { .. });
        if let Some(name) = name_field(ui, id, &item.name, is_board) {
            cmds.push(Command::ItemUpdate(command::ItemUpdate { name: Some(name), ..update(board, id) }));
        }
    });
    ui.add_space(6.0);

    egui::CollapsingHeader::new("Content").default_open(true).show(ui, |ui| {
        let mut push = |u: command::ItemUpdate| cmds.push(Command::ItemUpdate(u));
        match &item.kind {
            ItemKind::Note { text } => {
                let mut text = text.clone();
                if ui.add(egui::TextEdit::multiline(&mut text).desired_rows(4).desired_width(f32::INFINITY)).changed() {
                    push(command::ItemUpdate { text: Some(text), ..update(board, id) });
                }
            }
            ItemKind::Scene { title, body } => {
                let (mut title, mut body) = (title.clone(), body.clone());
                if ui.text_edit_singleline(&mut title).changed() {
                    push(command::ItemUpdate { title: Some(title), ..update(board, id) });
                }
                if ui.add(egui::TextEdit::multiline(&mut body).desired_rows(4).desired_width(f32::INFINITY)).changed() {
                    push(command::ItemUpdate { body: Some(body), ..update(board, id) });
                }
            }
            ItemKind::Text { text, font_size } => {
                let (mut text, mut font_size) = (text.clone(), *font_size);
                if ui.add(egui::TextEdit::multiline(&mut text).desired_rows(2).desired_width(f32::INFINITY)).changed() {
                    push(command::ItemUpdate { text: Some(text), ..update(board, id) });
                }
                if ui.add(egui::Slider::new(&mut font_size, 6.0..=160.0).text("size")).changed() {
                    push(command::ItemUpdate { font_size: Some(font_size), ..update(board, id) });
                }
            }
            ItemKind::Rect { radius } => {
                let mut radius = *radius;
                if ui.add(egui::Slider::new(&mut radius, 0.0..=120.0).text("corner radius")).changed() {
                    push(command::ItemUpdate { radius: Some(radius), ..update(board, id) });
                }
            }
            ItemKind::Ellipse => {
                ui.label("Ellipse");
            }
            ItemKind::Path { points, closed } => {
                ui.label(format!("{} points", points.len()));
                let mut closed = *closed;
                if ui.checkbox(&mut closed, "Closed").changed() {
                    push(command::ItemUpdate { closed: Some(closed), ..update(board, id) });
                }
            }
            ItemKind::Media { .. } => {
                let mut caption = item.caption.clone();
                if ui.add(egui::TextEdit::singleline(&mut caption).hint_text("caption")).changed() {
                    push(command::ItemUpdate { caption: Some(caption), ..update(board, id) });
                }
            }
            ItemKind::Wall { title } => {
                let mut title = title.clone();
                if ui.text_edit_singleline(&mut title).changed() {
                    push(command::ItemUpdate { title: Some(title), ..update(board, id) });
                }
            }
            ItemKind::BoardRef { .. } => {
                ui.label("Double-click the card to open this board.");
            }
            // ponytail: the new kinds get their inspector sections in phase 2; agents edit them over MCP.
            ItemKind::Page(_)
            | ItemKind::Bookmark(_)
            | ItemKind::Map(_)
            | ItemKind::File(_)
            | ItemKind::ImageStack(_)
            | ItemKind::Swatch(_)
            | ItemKind::Font(_)
            | ItemKind::Todo(_)
            | ItemKind::Table(_)
            | ItemKind::Kanban(_)
            | ItemKind::Drawing(_)
            | ItemKind::Comment(_)
            | ItemKind::Audio(_) => {
                ui.label(item.kind.label());
            }
        }
    });

    egui::CollapsingHeader::new("Style").default_open(true).show(ui, |ui| {
        let (mut fill, mut stroke, mut width, mut text) =
            (item.style.fill.0, item.style.stroke.0, item.style.stroke_width, item.style.text_color.0);
        egui::Grid::new("style").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            ui.label("Fill");
            if ui.color_edit_button_srgba_unmultiplied(&mut fill).changed() {
                cmds.push(Command::ItemStyle(command::ItemStyle { fill: Some(Rgba(fill)), ..style(board, id) }));
            }
            ui.end_row();
            ui.label("Stroke");
            ui.horizontal(|ui| {
                if ui.color_edit_button_srgba_unmultiplied(&mut stroke).changed() {
                    cmds.push(Command::ItemStyle(command::ItemStyle { stroke: Some(Rgba(stroke)), ..style(board, id) }));
                }
                if ui.add(egui::DragValue::new(&mut width).speed(0.2).range(0.0..=40.0)).changed() {
                    cmds.push(Command::ItemStyle(command::ItemStyle { stroke_width: Some(width), ..style(board, id) }));
                }
            });
            ui.end_row();
            if matches!(item.kind, ItemKind::Note { .. } | ItemKind::Scene { .. } | ItemKind::Text { .. }) {
                ui.label("Text");
                if ui.color_edit_button_srgba_unmultiplied(&mut text).changed() {
                    cmds.push(Command::ItemStyle(command::ItemStyle { text_color: Some(Rgba(text)), ..style(board, id) }));
                }
                ui.end_row();
            }
        });
    });

    egui::CollapsingHeader::new("Transform").default_open(true).show(ui, |ui| {
        if !matches!(item.kind, ItemKind::Text { .. }) {
            let mut size = item.transform.size;
            ui.horizontal(|ui| {
                ui.label("W");
                let w = ui.add(egui::DragValue::new(&mut size.x).speed(1.0).range(4.0..=10_000.0)).changed();
                ui.label("H");
                let h = ui.add(egui::DragValue::new(&mut size.y).speed(1.0).range(4.0..=10_000.0)).changed();
                if w || h {
                    cmds.push(Command::ItemTransform(command::ItemTransform { board, item: id, size: Some(size), ..Default::default() }));
                }
            });
        }
        ui.label(RichText::new("◆ = keyframe at playhead").small().color(theme::TEXT_DIM));
        egui::Grid::new("transform").num_columns(3).spacing([8.0, 4.0]).show(ui, |ui| {
            for prop in Prop::ALL {
                prop_row(app, ui, id, prop, &mut cmds);
                ui.end_row();
            }
        });
    });

    if let ItemKind::Scene { .. } = item.kind {
        egui::CollapsingHeader::new("Choices").default_open(true).show(ui, |ui| {
            let choices: Vec<(Id, String, String)> = app
                .doc
                .outgoing(id)
                .map(|l| (l.id, l.label.clone(), l.to.item_id().and_then(|to| app.doc.item(to)).map(|i| i.name.clone()).unwrap_or_default()))
                .collect();
            if choices.is_empty() {
                ui.label(RichText::new("Use Connect (C) or the green + handle to add choices.").color(theme::TEXT_DIM));
            }
            for (link, mut label, target) in choices {
                ui.horizontal(|ui| {
                    if ui.add(egui::TextEdit::singleline(&mut label).hint_text("choice text").desired_width(130.0)).changed() {
                        cmds.push(Command::LinkUpdate(command::LinkUpdate { board, link, label }));
                    }
                    ui.label(format!("➡ {target}"));
                    if ui.small_button("🗑").clicked() {
                        cmds.push(Command::LinkDelete(command::LinkDelete { board, link }));
                    }
                });
            }
        });
    }

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if ui.button("⬆ Forward").clicked() {
            cmds.push(Command::ItemsReorder(command::ItemsReorder { board, items: vec![id], to: Order::Forward }));
        }
        if ui.button("⬇ Back").clicked() {
            cmds.push(Command::ItemsReorder(command::ItemsReorder { board, items: vec![id], to: Order::Backward }));
        }
    });

    // Apply this frame's edits before Duplicate/Delete so they act on the edited item.
    for cmd in cmds {
        let _ = app.dispatch(cmd);
    }

    ui.horizontal(|ui| {
        if ui.button("Duplicate").clicked() {
            app.duplicate_selection();
        }
        if ui.button(RichText::new("Delete").color(theme::BLOOD)).clicked() {
            app.delete_selection();
        }
    });
}

/// The layer name field. Returns the new name when it should be dispatched.
///
/// A board card's name is the board's name, and `apply` trims it (empty → "Untitled"). Echoing
/// that back while the user types would eat trailing spaces, so for board cards the field keeps
/// its own text while focused and only sends non-empty names.
fn name_field(ui: &mut egui::Ui, item: Id, current: &str, is_board: bool) -> Option<String> {
    if !is_board {
        let mut name = current.to_owned();
        return ui.text_edit_singleline(&mut name).changed().then_some(name);
    }
    let edit_id = ui.make_persistent_id(("inspector-board-name", item));
    let buf_id = edit_id.with("buffer");
    let focused = ui.memory(|m| m.has_focus(edit_id));
    let mut name = focused.then(|| ui.data(|d| d.get_temp::<String>(buf_id))).flatten().unwrap_or_else(|| current.to_owned());
    let r = ui.add(egui::TextEdit::singleline(&mut name).id(edit_id));
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(buf_id, name.clone()));
    } else {
        ui.data_mut(|d| d.remove::<String>(buf_id));
    }
    (r.changed() && !name.trim().is_empty() && name.trim() != current).then_some(name)
}

fn prop_row(app: &FrankApp, ui: &mut egui::Ui, id: Id, prop: Prop, cmds: &mut Vec<Command>) {
    let (board, time, record) = (app.current, app.time, app.record);
    let Some(item) = app.doc.item(id) else { return };
    let now = app.doc.transform_at(item, time);
    let value = now.get(prop);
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
        let mut t = command::ItemTransform { board, item: id, time, record, ..Default::default() };
        match prop {
            // `pos` carries both coordinates; the other one keeps its current value.
            Prop::X => t.pos = Some(v2(shown, now.pos.y)),
            Prop::Y => t.pos = Some(v2(now.pos.x, shown)),
            Prop::Rotation => t.rotation = Some(shown.to_radians()),
            Prop::Scale => t.scale = Some(shown),
            Prop::Opacity => t.opacity = Some(shown / 100.0),
        }
        cmds.push(Command::ItemTransform(t));
    }

    let (icon, col) = match (has_key, animated) {
        (true, _) => ("◆", theme::PUMPKIN),
        (false, true) => ("◇", theme::PUMPKIN),
        (false, false) => ("◇", theme::TEXT_DIM),
    };
    let tip = if has_key { "Remove keyframe" } else { "Add keyframe at playhead" };
    if ui.add(egui::Button::new(RichText::new(icon).color(col)).frame(false)).on_hover_text(tip).clicked() {
        cmds.push(if has_key {
            Command::KeyRemove(command::KeyRemove { board, item: id, prop, time })
        } else {
            Command::KeySet(command::KeySet { board, item: id, prop, time, value, ease: None })
        });
    }
}
