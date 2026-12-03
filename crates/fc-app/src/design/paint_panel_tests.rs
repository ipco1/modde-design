//! The properties panel on layers with gradient fills: it shows fills of every kind, stops that follow a variable
//! and shadows, and what the canvas draws for them comes from the same list.

use super::canvas_tests::Harness;
use eframe::egui::{self, Pos2, Rect, vec2};
use fc_core::paint::{Effect, EffectKind, Fill, FillKind, GradientStop, PaintCommand, PaintUpdate, Shadow};
use fc_core::variables::{VariableSpec, VariableValue, VariablesCommand, VariablesSet};
use fc_core::{Command, ItemKind, Rgba, v2};

fn show_panel(harness: &mut Harness, frames: usize) {
    for _ in 0..frames {
        harness.time_secs += 1.0 / 60.0;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
            time: Some(harness.time_secs),
            ..Default::default()
        };
        let app = &mut harness.app;
        let mut output = harness.ctx.run_ui(input, |ui| crate::inspector::show(app, ui));
        output.textures_delta.clear();
    }
}

#[test]
fn the_panel_shows_every_kind_of_fill_with_bound_stops_and_a_bound_shadow_and_the_canvas_draws_them() {
    let mut harness = Harness::new("paint-panel");
    let board = harness.app.current;
    let brand = VariableSpec {
        name: "brand".into(),
        value: Some(VariableValue::Text("#F25B02".into())),
        ..VariableSpec::default()
    };
    let set = VariablesSet { board, variables: vec![brand], ..VariablesSet::default() };
    harness.app.dispatch(Command::Variables(VariablesCommand::Set(set))).unwrap();
    let card = harness.create(ItemKind::Rect { radius: 8.0 }, v2(0.0, 0.0), v2(160.0, 80.0));
    let mut bound = GradientStop::new(0.0, Rgba::rgb(0, 0, 0));
    bound.variable = Some("brand".into());
    let stops = vec![
        bound,
        GradientStop::new(0.5, Rgba::rgb(255, 255, 255)),
        GradientStop::new(1.0, Rgba::rgb(0, 0, 255)),
    ];
    let fill = |kind: FillKind| Fill { kind, opacity: 1.0, is_visible: true };
    let fills = vec![
        fill(FillKind::Solid { color: Rgba::rgb(10, 20, 30) }),
        fill(FillKind::Linear { angle_degrees: 90.0, stops: stops.clone() }),
        fill(FillKind::Radial { stops: stops.clone() }),
        fill(FillKind::Angular { angle_degrees: -90.0, stops }),
    ];
    let mut shadow = Shadow::new_drop();
    shadow.variable = Some("brand".into());
    let effects = vec![Effect { kind: EffectKind::DropShadow(shadow), is_visible: true }];
    let update = PaintUpdate { board, item: card, fills: Some(fills), effects: Some(effects), ..Default::default() };
    harness.app.dispatch(Command::Paint(PaintCommand::Update(update))).unwrap();
    let paint = harness.app.doc.item(card).unwrap().paint.clone().unwrap();
    let first_stop = &paint.fills[3].kind.stops().unwrap()[0];
    assert_eq!(first_stop.color, Rgba::rgb(0xF2, 0x5B, 0x02), "resolved from the variable");
    harness.app.sel.set(card);
    show_panel(&mut harness, 4);
    harness.frame(vec![]);
}

#[test]
fn a_frosted_shape_gets_a_blurred_picture_of_what_is_behind_it_and_a_gradient_text_draws() {
    use crate::media::glass::{GlassFrame, GlassRequest};
    use fc_core::paint::StrokeStyle;
    let mut harness = Harness::new("glass");
    let board = harness.app.current;
    let backdrop = harness.create(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(300.0, 200.0));
    let style = fc_core::command::ItemStyle { fill: Some(Rgba::rgb(255, 0, 0)), ..style_of(board, backdrop) };
    harness.app.dispatch(Command::ItemStyle(style)).unwrap();
    let frosted = harness.create(ItemKind::Rect { radius: 12.0 }, v2(40.0, 0.0), v2(100.0, 80.0));
    let blur = Effect { kind: EffectKind::BackgroundBlur { radius: 8.0 }, is_visible: true };
    let update = PaintUpdate { board, item: frosted, effects: Some(vec![blur]), ..Default::default() };
    harness.app.dispatch(Command::Paint(PaintCommand::Update(update))).unwrap();
    let headline = ItemKind::Text { text: "Headline".into(), font_size: 40.0 };
    let title = harness.create(headline, v2(-80.0, -60.0), v2(200.0, 50.0));
    let gradient = FillKind::Angular {
        angle_degrees: 0.0,
        stops: vec![GradientStop::new(0.0, Rgba::rgb(255, 0, 0)), GradientStop::new(1.0, Rgba::rgb(0, 0, 255))],
    };
    let fills = vec![Fill { kind: gradient, opacity: 1.0, is_visible: true }];
    let update = PaintUpdate { board, item: title, fills: Some(fills), ..Default::default() };
    harness.app.dispatch(Command::Paint(PaintCommand::Update(update))).unwrap();
    harness.app.sel.set(title);
    show_panel(&mut harness, 3);
    let wrong = PaintUpdate { board, item: title, stroke: Some(StrokeStyle::default()), ..Default::default() };
    assert!(harness.app.dispatch(Command::Paint(PaintCommand::Update(wrong))).is_err(), "a text has no stroke style");
    let item = harness.app.doc.item(frosted).unwrap().clone();
    let mut shown = None;
    for _ in 0..400 {
        harness.frame(vec![]);
        let request = GlassRequest { board, doc: &harness.app.doc, item: &item, display_px: 100.0 };
        if let GlassFrame::Ready { bounds, .. } = harness.app.media.glasses.frame(&harness.ctx, &request) {
            shown = Some(bounds);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let bounds = shown.expect("the worker made the picture");
    assert_eq!((bounds.min, bounds.max), (v2(-10.0, -40.0), v2(90.0, 40.0)), "the picture covers the shape's box");
    let alone = harness.create(ItemKind::Rect { radius: 0.0 }, v2(900.0, 900.0), v2(50.0, 50.0));
    let effects = Some(vec![Effect { kind: EffectKind::BackgroundBlur { radius: 8.0 }, is_visible: true }]);
    let update = PaintUpdate { board, item: alone, effects, ..Default::default() };
    harness.app.dispatch(Command::Paint(PaintCommand::Update(update))).unwrap();
    let lonely = harness.app.doc.item(alone).unwrap().clone();
    let request = GlassRequest { board, doc: &harness.app.doc, item: &lonely, display_px: 50.0 };
    let frame = harness.app.media.glasses.frame(&harness.ctx, &request);
    assert!(matches!(frame, GlassFrame::Nothing), "nothing behind it");
}

fn style_of(board: fc_core::BoardId, item: fc_core::Id) -> fc_core::command::ItemStyle {
    fc_core::command::ItemStyle { board, item, ..Default::default() }
}
