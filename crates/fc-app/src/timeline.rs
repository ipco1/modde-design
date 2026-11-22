//! Bottom timeline: transport controls, scrubbing, keyframe lanes.

use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, pos2, vec2};
use fc_core::{Ease, Id, Prop};

const LABEL_W: f32 = 170.0;
const ROW_H: f32 = 22.0;
const RULER_H: f32 = 22.0;

#[derive(Default)]
pub struct TimelineState {
    key_drag: Option<(Id, Prop, usize)>,
}

enum Row {
    Item(Id, String),
    Track(Id, Prop),
}

enum Action {
    Seek(f32),
    StartDrag(Id, Prop, usize),
    SetEase(Id, Prop, usize, Ease),
    Delete(Id, Prop, f32),
    Select(Id),
}

/// Keyframes every transform property of the selection at the playhead.
pub fn key_selection(app: &mut FrankApp) {
    for id in app.sel.items.clone() {
        let Some(item) = app.doc.item(id) else { continue };
        let tr = app.doc.transform_at(item, app.time);
        for prop in Prop::ALL {
            app.doc.timeline.set_key(id, prop, app.time, tr.get(prop));
        }
    }
}

fn snap(app: &FrankApp, t: f32) -> f32 {
    let fps = app.doc.timeline.fps.max(1.0);
    (t * fps).round() / fps
}

pub fn show(app: &mut FrankApp, ui: &mut egui::Ui) {
    controls(app, ui);
    ui.separator();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| lanes(app, ui));
}

fn controls(app: &mut FrankApp, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Motion").color(theme::PUMPKIN).strong());
        if ui.button("⏮").on_hover_text("Rewind (Home)").clicked() {
            app.time = 0.0;
        }
        let play = if app.playing { "⏸" } else { "▶" };
        if ui.button(play).on_hover_text("Play / pause (Space)").clicked() {
            app.playing = !app.playing;
        }
        ui.label(RichText::new(format!("{:>5.2}s /", app.time)).monospace());
        ui.add(egui::DragValue::new(&mut app.doc.timeline.duration).speed(0.1).range(0.5..=120.0).suffix(" s"));
        ui.checkbox(&mut app.doc.timeline.looping, "Loop");
        ui.separator();
        let rec_text = RichText::new("⏺ Record").color(if app.record { Color32::WHITE } else { theme::BLOOD });
        if ui
            .add(egui::Button::new(rec_text).selected(app.record))
            .on_hover_text("While on, every move / rotate / scale writes a keyframe at the playhead")
            .clicked()
        {
            app.record = !app.record;
        }
        if ui
            .add_enabled(!app.sel.items.is_empty(), egui::Button::new("◆ Key selection"))
            .on_hover_text("Keyframe all transform properties of the selection (K)")
            .clicked()
        {
            key_selection(app);
        }
    });
}

fn lanes(app: &mut FrankApp, ui: &mut egui::Ui) {
    let mut rows = Vec::new();
    for item in &app.doc.items {
        let props: Vec<Prop> = Prop::ALL.into_iter().filter(|p| app.doc.timeline.track(item.id, *p).is_some()).collect();
        if props.is_empty() {
            continue;
        }
        rows.push(Row::Item(item.id, item.name.clone()));
        rows.extend(props.into_iter().map(|p| Row::Track(item.id, p)));
    }

    let width = ui.available_width();
    let height = (RULER_H + rows.len() as f32 * ROW_H + 6.0).max(ui.available_height());
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let painter = ui.painter_at(rect);
    let lane = Rect::from_min_max(pos2(rect.min.x + LABEL_W, rect.min.y), rect.max);
    let dur = app.doc.timeline.duration.max(0.1);
    let span = (lane.width() - 16.0).max(1.0);
    let t2x = |t: f32| lane.min.x + 8.0 + t / dur * span;
    let x2t = |x: f32| ((x - lane.min.x - 8.0) / span * dur).clamp(0.0, dur);

    let scrub = ui.interact(lane, ui.scope_id().with("scrub"), Sense::click_and_drag());

    // Ruler.
    let ruler = Rect::from_min_size(lane.min, vec2(lane.width(), RULER_H));
    painter.rect_filled(ruler, 0.0, theme::BG);
    let step = if dur > 20.0 { 5.0 } else if dur > 8.0 { 1.0 } else { 0.5 };
    let mut t = 0.0;
    while t <= dur + 1e-3 {
        let x = t2x(t);
        let major = (t % 1.0).abs() < 1e-3;
        painter.vline(x, ruler.bottom() - if major { 8.0 } else { 4.0 }..=ruler.bottom(), Stroke::new(1.0, theme::TEXT_DIM));
        if major {
            painter.text(pos2(x + 3.0, ruler.top() + 2.0), Align2::LEFT_TOP, format!("{t:.0}s"), FontId::monospace(10.0), theme::TEXT_DIM);
        }
        t += step;
    }

    if rows.is_empty() {
        painter.text(
            lane.center(),
            Align2::CENTER_CENTER,
            "No animation yet. Select an item and click ◆ next to a property, or turn on ⏺ Record and move it.",
            FontId::proportional(13.0),
            theme::TEXT_DIM,
        );
    }

    let mut actions = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let y = rect.min.y + RULER_H + i as f32 * ROW_H;
        let row_rect = Rect::from_min_size(pos2(rect.min.x, y), vec2(width, ROW_H));
        let label_rect = Rect::from_min_size(row_rect.min, vec2(LABEL_W, ROW_H));
        match row {
            Row::Item(id, name) => {
                let selected = app.sel.items.contains(id);
                let bg = if selected { theme::ACCENT.gamma_multiply(0.25) } else { Color32::from_rgb(34, 29, 44) };
                painter.rect_filled(row_rect, 0.0, bg);
                painter.text(label_rect.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, name, FontId::proportional(13.0), Color32::WHITE);
                if ui.interact(label_rect, ui.scope_id().with(("row", *id)), Sense::click()).clicked() {
                    actions.push(Action::Select(*id));
                }
            }
            Row::Track(id, prop) => {
                if i % 2 == 0 {
                    painter.rect_filled(row_rect, 0.0, Color32::from_white_alpha(4));
                }
                painter.text(label_rect.left_center() + vec2(22.0, 0.0), Align2::LEFT_CENTER, prop.label(), FontId::proportional(12.0), theme::TEXT_DIM);
                let Some(track) = app.doc.timeline.track(*id, *prop) else { continue };
                let cy = row_rect.center().y;
                for w in track.keys.windows(2) {
                    let pts = [pos2(t2x(w[0].time), cy), pos2(t2x(w[1].time), cy)];
                    let stroke = Stroke::new(2.0, theme::PUMPKIN.gamma_multiply(0.45));
                    if w[0].ease == Ease::Hold {
                        painter.extend(Shape::dashed_line(&pts, stroke, 4.0, 4.0));
                    } else {
                        painter.line_segment(pts, stroke);
                    }
                }
                for (ki, key) in track.keys.iter().enumerate() {
                    let c = pos2(t2x(key.time), cy);
                    let r = Rect::from_center_size(c, vec2(14.0, 14.0));
                    let resp = ui.interact(r, ui.scope_id().with(("key", *id, *prop, ki)), Sense::click_and_drag());
                    let at_head = (key.time - app.time).abs() < fc_core::KEY_EPSILON;
                    let fill = if at_head { theme::PUMPKIN } else { Color32::from_rgb(255, 200, 150) };
                    let stroke = if resp.hovered() { Stroke::new(2.0, Color32::WHITE) } else { Stroke::new(1.0, theme::BG) };
                    painter.add(diamond(c, 6.0, fill, stroke));
                    if resp.drag_started() {
                        actions.push(Action::StartDrag(*id, *prop, ki));
                    }
                    if resp.clicked() {
                        actions.push(Action::Seek(key.time));
                    }
                    let (kid, kprop, ktime, kease) = (*id, *prop, key.time, key.ease);
                    resp.context_menu(|ui| {
                        ui.label(RichText::new("Easing (to next key)").small());
                        for ease in Ease::ALL {
                            if ui.selectable_label(kease == ease, ease.label()).clicked() {
                                actions.push(Action::SetEase(kid, kprop, ki, ease));
                                ui.close();
                            }
                        }
                        ui.separator();
                        if ui.button(RichText::new("Delete key").color(theme::BLOOD)).clicked() {
                            actions.push(Action::Delete(kid, kprop, ktime));
                            ui.close();
                        }
                    });
                    resp.on_hover_text(format!("{} @ {:.2}s = {:.2}\nDrag to retime · right-click for easing", prop.label(), key.time, key.value));
                }
            }
        }
    }

    // Playhead.
    let x = t2x(app.time);
    painter.vline(x, rect.y_range(), Stroke::new(1.5, theme::SLIME));
    painter.add(Shape::convex_polygon(
        vec![pos2(x - 6.0, rect.top()), pos2(x + 6.0, rect.top()), pos2(x, rect.top() + 8.0)],
        theme::SLIME,
        Stroke::NONE,
    ));

    for a in actions {
        match a {
            Action::Seek(t) => {
                app.time = t;
                app.playing = false;
            }
            Action::StartDrag(id, prop, ki) => app.timeline_ui.key_drag = Some((id, prop, ki)),
            Action::SetEase(id, prop, ki, ease) => {
                if let Some(k) = app.doc.timeline.track_mut(id, prop).and_then(|t| t.keys.get_mut(ki)) {
                    k.ease = ease;
                }
            }
            Action::Delete(id, prop, t) => app.doc.timeline.remove_key(id, prop, t),
            Action::Select(id) => app.sel.set(id),
        }
    }

    let (down, pointer) = ui.input(|i| (i.pointer.primary_down(), i.pointer.latest_pos()));
    if let Some((id, prop, ki)) = app.timeline_ui.key_drag {
        match (down, pointer) {
            (true, Some(p)) => {
                let t = snap(app, x2t(p.x));
                let ki = app.doc.timeline.move_key(id, prop, ki, t);
                app.timeline_ui.key_drag = Some((id, prop, ki));
                app.time = t;
                app.playing = false;
            }
            _ => app.timeline_ui.key_drag = None,
        }
    } else if (scrub.clicked() || scrub.dragged())
        && let Some(p) = scrub.interact_pointer_pos()
    {
        app.time = snap(app, x2t(p.x));
        app.playing = false;
    }
}

fn diamond(c: Pos2, r: f32, fill: Color32, stroke: Stroke) -> Shape {
    Shape::convex_polygon(vec![c + vec2(0.0, -r), c + vec2(r, 0.0), c + vec2(0.0, r), c + vec2(-r, 0.0)], fill, stroke)
}
